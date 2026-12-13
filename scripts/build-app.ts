import { spawnSync } from 'node:child_process';
import {
	chmodSync,
	copyFileSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readdirSync,
	readFileSync,
	rmSync,
	symlinkSync,
	writeFileSync,
} from 'node:fs';
import path from 'node:path';
import {
	APP_BINARY,
	APP_ICON,
	type AppIdentity,
	appVersion,
	buildRevision,
	developmentIdentity,
	dmgFileName,
	INFO_PLIST_TEMPLATE,
	LICENSE_RESOURCES,
	productionIdentity,
} from './app-bundle';

export type BuildProfile = 'release' | 'debug';
type RequestedBundle = 'app' | 'dmg';

export interface BuildRequest {
	profile: BuildProfile;
	bundles: Set<RequestedBundle>;
	features: string[];
}

export interface BundlePaths {
	productName: string;
	binaryPath: string;
	bundleDir: string;
	canonicalAppPath: string;
	executablePath: string;
	applicationsAppPath: string;
	dmgDir: string;
}

const MINIMUM_MACOS = '13.0';
const ICON_FILE = 'icon.icns';

export function assertSupportedMacOsHost(platform = process.platform, arch = process.arch): void {
	if (platform !== 'darwin') {
		throw new Error(
			`Packaging the AudioBook Boss app needs macOS on Apple Silicon. Refusing host platform '${platform}'.`,
		);
	}
	if (arch !== 'arm64') {
		throw new Error(
			`AudioBook Boss supports only native Apple Silicon macOS hosts. Refusing host architecture '${arch}'.`,
		);
	}
}

function bundleNames(value: string): RequestedBundle[] {
	return value.split(',').flatMap((raw) => {
		const entry = raw.trim().toLowerCase();
		if (entry === 'all') return ['app', 'dmg'] as RequestedBundle[];
		if (entry === 'app' || entry === 'dmg') return [entry];
		throw new Error(`Unknown bundle '${raw}'. Pass app, dmg, or all.`);
	});
}

export function parseBuildArgs(args: string[]): BuildRequest {
	const request: BuildRequest = { profile: 'release', bundles: new Set(), features: [] };
	for (let index = 0; index < args.length; index += 1) {
		const token = args[index];
		const value = () => {
			const next = args[index + 1];
			if (next === undefined || next.startsWith('-')) throw new Error(`${token} needs a value.`);
			index += 1;
			return next;
		};
		if (token === '--debug' || token === '-d') {
			request.profile = 'debug';
		} else if (token === '--bundles' || token === '-b') {
			for (const bundle of bundleNames(value())) request.bundles.add(bundle);
		} else if (token.startsWith('--bundles=')) {
			for (const bundle of bundleNames(token.slice('--bundles='.length))) {
				request.bundles.add(bundle);
			}
		} else if (token === '--features' || token === '-f') {
			request.features.push(value());
		} else if (token.startsWith('--features=')) {
			request.features.push(token.slice('--features='.length));
		} else {
			throw new Error(`Unknown option '${token}'. Pass --debug, --bundles, or --features.`);
		}
	}
	if (request.bundles.size === 0) {
		request.bundles.add('app');
		request.bundles.add('dmg');
	}
	return request;
}

export function bundleIdentity(repoRoot: string, profile: BuildProfile): AppIdentity {
	return profile === 'debug' ? developmentIdentity(repoRoot) : productionIdentity();
}

export function resolveMacOsBundlePaths(
	repoRoot: string,
	applicationsDir = '/Applications',
	profile: BuildProfile = 'release',
): BundlePaths {
	const { productName } = bundleIdentity(repoRoot, profile);
	const bundleDir = path.join(repoRoot, `target/${profile}/bundle/macos`);
	const canonicalAppPath = path.join(bundleDir, `${productName}.app`);
	return {
		productName,
		binaryPath: path.join(repoRoot, `target/${profile}/${APP_BINARY}`),
		bundleDir,
		canonicalAppPath,
		executablePath: path.join(canonicalAppPath, 'Contents', 'MacOS', APP_BINARY),
		applicationsAppPath: path.join(applicationsDir, `${productName}.app`),
		dmgDir: path.join(repoRoot, `target/${profile}/bundle/dmg`),
	};
}

export function cargoBuildArgs(request: Pick<BuildRequest, 'profile' | 'features'>): string[] {
	return [
		'build',
		'--locked',
		...(request.profile === 'release' ? ['--release'] : []),
		'-p',
		APP_BINARY,
		...request.features.flatMap((features) => ['--features', features]),
	];
}

export function buildAppBinary(
	repoRoot: string,
	request: Pick<BuildRequest, 'profile' | 'features'>,
	commandRunner: typeof spawnSync = spawnSync,
): void {
	const revision = buildRevision(repoRoot);
	console.log(`[build-app] cargo ${cargoBuildArgs(request).join(' ')} (revision ${revision})`);
	runCheckedCommand(commandRunner, 'cargo', cargoBuildArgs(request), {
		cwd: repoRoot,
		env: { ...process.env, ABB_BUILD_REVISION: revision },
	});
}

function escapeXml(value: string): string {
	return value
		.replaceAll('&', '&amp;')
		.replaceAll('<', '&lt;')
		.replaceAll('>', '&gt;')
		.replaceAll('"', '&quot;');
}

export function renderInfoPlist(template: string, identity: AppIdentity, version: string): string {
	const fields: [string, string | boolean][] = [
		['CFBundleDevelopmentRegion', 'en'],
		['CFBundleDisplayName', identity.productName],
		['CFBundleExecutable', APP_BINARY],
		['CFBundleIconFile', ICON_FILE],
		['CFBundleIdentifier', identity.identifier],
		['CFBundleInfoDictionaryVersion', '6.0'],
		['CFBundleName', identity.productName],
		['CFBundlePackageType', 'APPL'],
		['CFBundleShortVersionString', version],
		['CFBundleVersion', version],
		['LSApplicationCategoryType', 'public.app-category.utilities'],
		['LSMinimumSystemVersion', MINIMUM_MACOS],
		['NSHighResolutionCapable', true],
	];
	const opening = template.indexOf('<dict>');
	if (opening === -1) throw new Error(`${INFO_PLIST_TEMPLATE} has no top-level <dict>.`);
	const taken = fields.map(([key]) => key).filter((key) => template.includes(`<key>${key}</key>`));
	if (taken.length > 0) {
		throw new Error(
			`${INFO_PLIST_TEMPLATE} sets ${taken.join(', ')}, which scripts/build-app.ts owns. Fix: delete those keys from the template.`,
		);
	}
	const rendered = fields
		.map(([key, value]) => {
			const element =
				typeof value === 'boolean' ? `<${value}/>` : `<string>${escapeXml(value)}</string>`;
			return `\t<key>${key}</key>\n\t${element}\n`;
		})
		.join('');
	const insertAt = opening + '<dict>'.length + 1;
	return `${template.slice(0, insertAt)}${rendered}${template.slice(insertAt)}`;
}

export function assembleAppBundle(
	repoRoot: string,
	paths: BundlePaths,
	identity: AppIdentity,
	version: string,
): void {
	if (!existsSync(paths.binaryPath)) {
		throw new Error(`Expected the built app binary at ${paths.binaryPath}`);
	}
	rmSync(paths.canonicalAppPath, { force: true, recursive: true });
	const contents = path.join(paths.canonicalAppPath, 'Contents');
	const resources = path.join(contents, 'Resources');
	mkdirSync(path.dirname(paths.executablePath), { recursive: true });
	mkdirSync(path.join(resources, 'licenses'), { recursive: true });

	copyFileSync(paths.binaryPath, paths.executablePath);
	chmodSync(paths.executablePath, 0o755);
	copyFileSync(path.join(repoRoot, APP_ICON), path.join(resources, ICON_FILE));
	for (const [source, target] of LICENSE_RESOURCES) {
		copyFileSync(path.join(repoRoot, source), path.join(resources, target));
	}
	const template = readFileSync(path.join(repoRoot, INFO_PLIST_TEMPLATE), 'utf8');
	writeFileSync(path.join(contents, 'Info.plist'), renderInfoPlist(template, identity, version));
	writeFileSync(path.join(contents, 'PkgInfo'), 'APPL????');
}

export function signAppBundle(appPath: string, commandRunner: typeof spawnSync = spawnSync): void {
	runCheckedCommand(commandRunner, 'codesign', ['--force', '--deep', '--sign', '-', appPath]);
}

export function verifyMacOsBundle(
	paths: BundlePaths,
	commandRunner: typeof spawnSync = spawnSync,
): void {
	if (!existsSync(paths.canonicalAppPath)) {
		throw new Error(`Expected canonical app bundle at ${paths.canonicalAppPath}`);
	}
	if (!existsSync(paths.executablePath)) {
		throw new Error(`Expected app executable at ${paths.executablePath}`);
	}
	const macOsDir = path.dirname(paths.executablePath);
	const unexpectedExecutables = readdirSync(macOsDir).filter(
		(entry) => entry !== path.basename(paths.executablePath),
	);
	if (unexpectedExecutables.length > 0) {
		throw new Error(
			[
				`Packaged app contains unexpected executables under ${macOsDir}:`,
				...unexpectedExecutables.toSorted(),
			].join('\n'),
		);
	}

	runCheckedCommand(commandRunner, 'plutil', [
		'-lint',
		path.join(paths.canonicalAppPath, 'Contents', 'Info.plist'),
	]);
	verifyMacOsExecutableArchitecture(paths.executablePath, commandRunner);
	verifyMacOsExecutableLinks(paths.executablePath, commandRunner);
	runCheckedCommand(commandRunner, 'codesign', [
		'--verify',
		'--deep',
		'--strict',
		paths.canonicalAppPath,
	]);
}

export function verifyBundleIdentity(
	paths: BundlePaths,
	expectedIdentifier: string,
	commandRunner: typeof spawnSync = spawnSync,
): string {
	const plistPath = path.join(paths.canonicalAppPath, 'Contents', 'Info.plist');
	const result = commandRunner(
		'plutil',
		['-extract', 'CFBundleIdentifier', 'raw', '-o', '-', plistPath],
		{ encoding: 'utf8' },
	);
	if (result.status !== 0) {
		throw new Error(result.stderr.trim() || `plutil failed for ${plistPath}`);
	}
	const bundleId = result.stdout.trim();
	if (bundleId !== expectedIdentifier) {
		throw new Error(
			`Bundle ${paths.canonicalAppPath} carries bundle id ${bundleId}, expected ${expectedIdentifier}`,
		);
	}
	return `app_bundle path=${JSON.stringify(paths.canonicalAppPath)} bundle_id=${bundleId}`;
}

function verifyMacOsExecutableLinks(executablePath: string, commandRunner: typeof spawnSync): void {
	const result = commandRunner('otool', ['-L', executablePath], { encoding: 'utf8' });
	if (result.status !== 0) {
		throw new Error(result.stderr.trim() || `otool failed for ${executablePath}`);
	}
	const forbiddenMatches = findForbiddenLinkedLibraries(result.stdout);
	if (forbiddenMatches.length > 0) {
		throw new Error(
			[`Packaged app still links external libraries: ${executablePath}`, ...forbiddenMatches].join(
				'\n',
			),
		);
	}
}

function verifyMacOsExecutableArchitecture(
	executablePath: string,
	commandRunner: typeof spawnSync,
): void {
	const result = commandRunner('lipo', ['-archs', executablePath], { encoding: 'utf8' });
	if (result.status !== 0) {
		throw new Error(result.stderr.trim() || `lipo failed for ${executablePath}`);
	}
	const unsupportedArchitectures = findUnsupportedMacOsArchitectures(result.stdout);
	if (unsupportedArchitectures.length > 0) {
		throw new Error(
			[
				`Packaged app contains unsupported macOS architectures: ${executablePath}`,
				...unsupportedArchitectures,
			].join('\n'),
		);
	}
}

export function findForbiddenLinkedLibraries(otoolOutput: string): string[] {
	return otoolOutput
		.split('\n')
		.slice(1)
		.map((line) => line.trim().replace(/\s+\(compatibility version .*\)$/, ''))
		.filter(
			(line) =>
				line.length > 0 && !line.startsWith('/System/Library/') && !line.startsWith('/usr/lib/'),
		);
}

export function findUnsupportedMacOsArchitectures(lipoOutput: string): string[] {
	return lipoOutput
		.trim()
		.split(/\s+/)
		.filter((arch) => arch.length > 0)
		.filter((arch) => arch !== 'arm64' && arch !== 'arm64e');
}

export function createDmg(
	paths: BundlePaths,
	version: string,
	commandRunner: typeof spawnSync = spawnSync,
): string {
	mkdirSync(paths.dmgDir, { recursive: true });
	const dmgPath = path.join(paths.dmgDir, dmgFileName(paths.productName, version));
	const staging = mkdtempSync(path.join(path.dirname(paths.dmgDir), 'dmg-staging-'));
	try {
		runCheckedCommand(commandRunner, 'ditto', [
			paths.canonicalAppPath,
			path.join(staging, path.basename(paths.canonicalAppPath)),
		]);
		symlinkSync('/Applications', path.join(staging, 'Applications'));
		runCheckedCommand(commandRunner, 'hdiutil', [
			'create',
			'-volname',
			paths.productName,
			'-srcfolder',
			staging,
			'-ov',
			'-format',
			'UDZO',
			dmgPath,
		]);
	} finally {
		rmSync(staging, { force: true, recursive: true });
	}
	return dmgPath;
}

export function verifyDmgBundle(
	dmgPath: string,
	commandRunner: typeof spawnSync = spawnSync,
): void {
	if (!existsSync(dmgPath)) {
		throw new Error(`Expected dmg artifact at ${dmgPath}`);
	}
	runCheckedCommand(commandRunner, 'hdiutil', ['verify', dmgPath]);
}

export function installLocalApplicationBundle(
	paths: BundlePaths,
	commandRunner: typeof spawnSync = spawnSync,
): void {
	if (!existsSync(paths.canonicalAppPath)) {
		throw new Error(`Expected canonical app bundle at ${paths.canonicalAppPath}`);
	}

	rmSync(paths.applicationsAppPath, { force: true, recursive: true });

	runCheckedCommand(commandRunner, 'ditto', [paths.canonicalAppPath, paths.applicationsAppPath]);
	signAppBundle(paths.applicationsAppPath, commandRunner);
	runCheckedCommand(commandRunner, 'codesign', [
		'--verify',
		'--deep',
		'--strict',
		'--verbose=2',
		paths.applicationsAppPath,
	]);
	runCheckedCommand(commandRunner, launchServicesRegisterPath(), ['-f', paths.applicationsAppPath]);
	runCheckedCommand(commandRunner, 'mdimport', [paths.applicationsAppPath]);
}

export function pruneLocalInstallArtifacts(paths: BundlePaths): string[] {
	if (!existsSync(paths.canonicalAppPath)) return [];
	rmSync(paths.canonicalAppPath, { force: true, recursive: true });
	return [paths.canonicalAppPath];
}

function runCheckedCommand(
	commandRunner: typeof spawnSync,
	command: string,
	args: string[],
	options: { cwd?: string; env?: NodeJS.ProcessEnv } = {},
): void {
	const result = commandRunner(command, args, { ...options, stdio: 'inherit' });
	if (result.error) {
		throw result.error;
	}
	if (result.status !== 0) {
		throw new Error(`${command} failed with status ${result.status}`);
	}
}

function launchServicesRegisterPath(): string {
	return [
		'/System/Library/Frameworks/CoreServices.framework',
		'Frameworks/LaunchServices.framework/Support/lsregister',
	].join('/');
}

export function buildApp(repoRoot: string, request: BuildRequest): BundlePaths {
	assertSupportedMacOsHost();
	const identity = bundleIdentity(repoRoot, request.profile);
	const version = appVersion(repoRoot);
	const paths = resolveMacOsBundlePaths(repoRoot, undefined, request.profile);

	buildAppBinary(repoRoot, request);
	assembleAppBundle(repoRoot, paths, identity, version);
	signAppBundle(paths.canonicalAppPath);
	verifyMacOsBundle(paths);
	console.log(verifyBundleIdentity(paths, identity.identifier));

	if (request.bundles.has('dmg')) {
		const dmgPath = createDmg(paths, version);
		verifyDmgBundle(dmgPath);
		console.log(`dmg path=${JSON.stringify(dmgPath)}`);
	}
	return paths;
}

if (import.meta.main) {
	try {
		buildApp(path.resolve(import.meta.dir, '..'), parseBuildArgs(process.argv.slice(2)));
	} catch (error) {
		console.error(`[build-app] ${error instanceof Error ? error.message : String(error)}`);
		process.exit(1);
	}
}
