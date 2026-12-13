import { spawnSync } from 'node:child_process';
import {
	existsSync,
	lstatSync,
	mkdirSync,
	mkdtempSync,
	readFileSync,
	readlinkSync,
	rmSync,
	statSync,
	writeFileSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterAll, describe, expect, it } from 'bun:test';

import {
	APP_ICON,
	developmentIdentity,
	developmentIdentityForRoot,
	INFO_PLIST_TEMPLATE,
	LICENSE_RESOURCES,
	PRODUCTION_IDENTIFIER,
	PRODUCT_NAME,
} from './app-bundle';
import {
	assembleAppBundle,
	assertSupportedMacOsHost,
	cargoBuildArgs,
	createDmg,
	findForbiddenLinkedLibraries,
	findUnsupportedMacOsArchitectures,
	installLocalApplicationBundle,
	parseBuildArgs,
	pruneLocalInstallArtifacts,
	renderInfoPlist,
	resolveMacOsBundlePaths,
	verifyBundleIdentity,
	verifyDmgBundle,
	verifyMacOsBundle,
} from './build-app';

const repoRoot = path.resolve(import.meta.dirname, '..');
const tempRoots: string[] = [];
type Call = { args: string[]; command: string };

function scratch(): string {
	const root = mkdtempSync(path.join(os.tmpdir(), 'abb-build-app-'));
	tempRoots.push(root);
	return root;
}

function recording(stdout: (command: string, args: string[]) => string = () => '') {
	const calls: Call[] = [];
	const runner = ((command: string, args: string[]) => {
		calls.push({ command, args });
		return { status: 0, stdout: stdout(command, args), stderr: '' };
	}) as unknown as typeof spawnSync;
	return { calls, runner };
}

afterAll(() => {
	for (const root of tempRoots.splice(0)) rmSync(root, { force: true, recursive: true });
});

describe('identity', () => {
	it('matches the identity the GPUI app derives at launch', () => {
		const source = readFileSync(
			path.join(repoRoot, 'crates/abb-app/src/platform/identity.rs'),
			'utf8',
		);
		expect(source).toContain(`PRODUCT_NAME: &str = "${PRODUCT_NAME}"`);
		expect(source).toContain(`PRODUCTION_IDENTIFIER: &str = "${PRODUCTION_IDENTIFIER}"`);
		expect(source).toContain('const CHECKOUT_ID_LEN: usize = 12;');
		expect(source).toContain('const DEV_NAME_ID_LEN: usize = 6;');
		expect(developmentIdentityForRoot('/tmp/abb-checkout').identifier).toBe(
			'com.audiobook-boss.dev.176ad3dd2cbb',
		);
		const { identifier, productName } = developmentIdentity(repoRoot);
		expect(identifier).toMatch(/^com\.audiobook-boss\.dev\.[0-9a-f]{12}$/);
		expect(productName).toBe(`AudioBook Boss Dev ${identifier.slice(-12, -6)}`);
	});
});

describe('parseBuildArgs', () => {
	it('reads the profile, bundles, and extra cargo features', () => {
		expect(parseBuildArgs([])).toEqual({
			profile: 'release',
			bundles: new Set(['app', 'dmg']),
			features: [],
		});
		expect(parseBuildArgs(['--debug', '--bundles', 'app'])).toEqual({
			profile: 'debug',
			bundles: new Set(['app']),
			features: [],
		});
		expect(parseBuildArgs(['--bundles=app,dmg', '-f', 'x']).bundles).toEqual(
			new Set(['app', 'dmg']),
		);
		expect(parseBuildArgs(['--bundles', 'all']).bundles).toEqual(new Set(['app', 'dmg']));
		expect(parseBuildArgs(['--features=a,b', '--features', 'c']).features).toEqual(['a,b', 'c']);
	});

	it('refuses an unknown option, bundle, or missing value', () => {
		expect(() => parseBuildArgs(['--target', 'x86_64'])).toThrow("Unknown option '--target'");
		expect(() => parseBuildArgs(['--bundles', 'msi'])).toThrow("Unknown bundle 'msi'");
		expect(() => parseBuildArgs(['--features'])).toThrow('--features needs a value');
	});

	it('builds the abb-app package locked, in the requested profile', () => {
		expect(cargoBuildArgs({ profile: 'release', features: [] })).toEqual([
			'build',
			'--locked',
			'--release',
			'-p',
			'abb-app',
		]);
		expect(cargoBuildArgs({ profile: 'debug', features: ['x'] })).toEqual([
			'build',
			'--locked',
			'-p',
			'abb-app',
			'--features',
			'x',
		]);
	});
});

describe('resolveMacOsBundlePaths', () => {
	it('names the release bundle after the product and the debug bundle after the checkout', () => {
		const release = resolveMacOsBundlePaths(repoRoot, '/Apps');
		expect(release.binaryPath).toBe(path.join(repoRoot, 'target/release/abb-app'));
		expect(release.canonicalAppPath).toBe(
			path.join(repoRoot, 'target/release/bundle/macos/AudioBook Boss.app'),
		);
		expect(release.executablePath).toBe(
			path.join(release.canonicalAppPath, 'Contents/MacOS/abb-app'),
		);
		expect(release.applicationsAppPath).toBe('/Apps/AudioBook Boss.app');
		expect(release.dmgDir).toBe(path.join(repoRoot, 'target/release/bundle/dmg'));

		const debug = resolveMacOsBundlePaths(repoRoot, '/Apps', 'debug');
		expect(debug.canonicalAppPath).toBe(
			path.join(
				repoRoot,
				`target/debug/bundle/macos/${developmentIdentity(repoRoot).productName}.app`,
			),
		);
	});
});

describe('renderInfoPlist', () => {
	const template = readFileSync(path.join(repoRoot, INFO_PLIST_TEMPLATE), 'utf8');
	const identity = { identifier: 'com.example.dev.abc', productName: 'A & B' };

	it('adds the bundle keys and keeps the document types', () => {
		const plist = renderInfoPlist(template, identity, '1.2.3');
		for (const fragment of [
			'<key>CFBundleExecutable</key>\n\t<string>abb-app</string>',
			'<key>CFBundleIdentifier</key>\n\t<string>com.example.dev.abc</string>',
			'<key>CFBundleName</key>\n\t<string>A &amp; B</string>',
			'<key>CFBundleShortVersionString</key>\n\t<string>1.2.3</string>',
			'<key>CFBundleVersion</key>\n\t<string>1.2.3</string>',
			'<key>CFBundleIconFile</key>\n\t<string>icon.icns</string>',
			'<key>CFBundlePackageType</key>\n\t<string>APPL</string>',
			'<key>LSMinimumSystemVersion</key>\n\t<string>13.0</string>',
			'<key>NSHighResolutionCapable</key>\n\t<true/>',
			'<string>public.mpeg-4-audio</string>',
			'<key>LSHandlerRank</key>\n\t\t\t<string>Alternate</string>',
		]) {
			expect(plist).toContain(fragment);
		}
	});

	it('refuses a template that sets a key the build owns', () => {
		const owned = template.replace(
			'<dict>',
			'<dict>\n\t<key>CFBundleIdentifier</key>\n\t<string>x</string>',
		);
		expect(() => renderInfoPlist(owned, identity, '1.2.3')).toThrow(
			'sets CFBundleIdentifier, which scripts/build-app.ts owns',
		);
	});

	it.skipIf(process.platform !== 'darwin')('renders a plist plutil accepts', () => {
		const root = scratch();
		const file = path.join(root, 'Info.plist');
		writeFileSync(file, renderInfoPlist(template, identity, '1.2.3'));
		const lint = spawnSync('plutil', ['-lint', file], { encoding: 'utf8' });
		expect(lint.status, lint.stdout + lint.stderr).toBe(0);
	});
});

describe('assembleAppBundle', () => {
	it('lays out the executable, icon, license notices, Info.plist, and PkgInfo', () => {
		const root = scratch();
		const paths = {
			...resolveMacOsBundlePaths(repoRoot),
			binaryPath: path.join(root, 'abb-app'),
			canonicalAppPath: path.join(root, 'Test.app'),
			executablePath: path.join(root, 'Test.app/Contents/MacOS/abb-app'),
		};
		writeFileSync(paths.binaryPath, 'binary');
		mkdirSync(path.join(paths.canonicalAppPath, 'Contents/MacOS'), { recursive: true });
		writeFileSync(path.join(paths.canonicalAppPath, 'Contents/MacOS/stale'), 'old');

		assembleAppBundle(repoRoot, paths, { identifier: 'com.x', productName: 'Test' }, '9.9.9');

		const contents = path.join(paths.canonicalAppPath, 'Contents');
		expect(readFileSync(paths.executablePath, 'utf8')).toBe('binary');
		expect(statSync(paths.executablePath).mode & 0o777).toBe(0o755);
		expect(existsSync(path.join(contents, 'MacOS/stale'))).toBe(false);
		expect(readFileSync(path.join(contents, 'Resources/icon.icns'))).toEqual(
			readFileSync(path.join(repoRoot, APP_ICON)),
		);
		for (const [source, target] of LICENSE_RESOURCES) {
			expect(readFileSync(path.join(contents, 'Resources', target))).toEqual(
				readFileSync(path.join(repoRoot, source)),
			);
		}
		expect(readFileSync(path.join(contents, 'Info.plist'), 'utf8')).toContain(
			'<string>9.9.9</string>',
		);
		expect(readFileSync(path.join(contents, 'PkgInfo'), 'utf8')).toBe('APPL????');
	});

	it('refuses to package a binary that was not built', () => {
		const root = scratch();
		const paths = { ...resolveMacOsBundlePaths(root), binaryPath: path.join(root, 'missing') };
		expect(() =>
			assembleAppBundle(repoRoot, paths, { identifier: 'x', productName: 'x' }, '1.0.0'),
		).toThrow('Expected the built app binary');
	});
});

describe('verifyMacOsBundle', () => {
	function packagedApp() {
		const root = scratch();
		const paths = resolveMacOsBundlePaths(root);
		mkdirSync(path.dirname(paths.executablePath), { recursive: true });
		writeFileSync(paths.executablePath, 'app');
		return paths;
	}

	it('lints the plist, checks the architecture and links, and verifies the signature', () => {
		const paths = packagedApp();
		const { calls, runner } = recording((command, args) =>
			command === 'lipo'
				? 'arm64\n'
				: `${args[1]}:\n\t/System/Library/Frameworks/Foundation.framework/Foundation (compatibility version 300.0.0)\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0)\n`,
		);
		expect(() => verifyMacOsBundle(paths, runner)).not.toThrow();
		expect(calls).toEqual([
			{
				command: 'plutil',
				args: ['-lint', path.join(paths.canonicalAppPath, 'Contents/Info.plist')],
			},
			{ command: 'lipo', args: ['-archs', paths.executablePath] },
			{ command: 'otool', args: ['-L', paths.executablePath] },
			{ command: 'codesign', args: ['--verify', '--deep', '--strict', paths.canonicalAppPath] },
		]);
	});

	it('rejects an invalid signature', () => {
		const paths = packagedApp();
		const runner = ((command: string) => ({
			status: command === 'codesign' ? 1 : 0,
			stdout: command === 'lipo' ? 'arm64' : 'x:\n',
			stderr: '',
		})) as unknown as typeof spawnSync;
		expect(() => verifyMacOsBundle(paths, runner)).toThrow('codesign failed with status 1');
	});

	it('rejects an unexpected executable before inspecting the bundle', () => {
		const paths = packagedApp();
		writeFileSync(path.join(path.dirname(paths.executablePath), 'helper'), 'unexpected');
		const { calls, runner } = recording();
		expect(() => verifyMacOsBundle(paths, runner)).toThrow(
			'Packaged app contains unexpected executables',
		);
		expect(calls).toEqual([]);
	});
});

describe('findForbiddenLinkedLibraries', () => {
	it('allows only system frameworks and libraries', () => {
		const output = [
			'/tmp/AudioBook Boss.app/Contents/MacOS/abb-app:',
			'\t/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit (compatibility version 45.0.0, current version 2575.0.0)',
			'\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1351.0.0)',
			'\t/opt/homebrew/opt/ffmpeg/lib/libavcodec.62.dylib (compatibility version 62.0.0, current version 62.1.0)',
			'\t/usr/local/opt/opus/lib/libopus.0.dylib (compatibility version 11.0.0, current version 11.0.0)',
			'\t@rpath/libfoo.dylib (compatibility version 1.0.0, current version 1.0.0)',
		].join('\n');

		expect(findForbiddenLinkedLibraries(output)).toEqual([
			'/opt/homebrew/opt/ffmpeg/lib/libavcodec.62.dylib',
			'/usr/local/opt/opus/lib/libopus.0.dylib',
			'@rpath/libfoo.dylib',
		]);
	});
});

describe('verifyBundleIdentity', () => {
	it('reports the bundle only when it carries the expected bundle id', () => {
		const paths = resolveMacOsBundlePaths(repoRoot, '/Apps', 'debug');
		const { identifier } = developmentIdentity(repoRoot);
		const reading = (bundleId: string) => recording(() => `${bundleId}\n`).runner;
		expect(verifyBundleIdentity(paths, identifier, reading(identifier))).toBe(
			`app_bundle path=${JSON.stringify(paths.canonicalAppPath)} bundle_id=${identifier}`,
		);
		expect(() => verifyBundleIdentity(paths, identifier, reading(PRODUCTION_IDENTIFIER))).toThrow(
			`carries bundle id ${PRODUCTION_IDENTIFIER}, expected ${identifier}`,
		);
	});
});

describe('createDmg', () => {
	it('stages the app beside an Applications link and writes a compressed image', () => {
		const root = scratch();
		const paths = resolveMacOsBundlePaths(root);
		let staged: string[] = [];
		const { calls, runner } = recording((command, args) => {
			if (command === 'hdiutil') {
				const staging = args[args.indexOf('-srcfolder') + 1];
				staged = [
					lstatSync(path.join(staging, 'Applications')).isSymbolicLink()
						? readlinkSync(path.join(staging, 'Applications'))
						: 'not a link',
				];
			}
			return '';
		});

		const dmg = createDmg(paths, '1.2.3', runner);

		expect(dmg).toBe(path.join(root, 'target/release/bundle/dmg/AudioBook Boss_1.2.3_aarch64.dmg'));
		expect(staged).toEqual(['/Applications']);
		expect(calls.map((call) => call.command)).toEqual(['ditto', 'hdiutil']);
		expect(calls[1]?.args).toEqual([
			'create',
			'-volname',
			'AudioBook Boss',
			'-srcfolder',
			expect.stringContaining('dmg-staging-'),
			'-ov',
			'-format',
			'UDZO',
			dmg,
		]);
		expect(existsSync(calls[1]?.args[4] ?? '')).toBe(false);
	});

	it('verifies an image that exists and refuses a missing one', () => {
		const root = scratch();
		const dmg = path.join(root, 'x.dmg');
		const { calls, runner } = recording();
		expect(() => verifyDmgBundle(dmg, runner)).toThrow(`Expected dmg artifact at ${dmg}`);
		writeFileSync(dmg, '');
		verifyDmgBundle(dmg, runner);
		expect(calls).toEqual([{ command: 'hdiutil', args: ['verify', dmg] }]);
	});
});

describe('installLocalApplicationBundle', () => {
	it('copies, signs, verifies, registers, and imports the Applications bundle', () => {
		const root = scratch();
		const paths = resolveMacOsBundlePaths(root, path.join(root, 'Applications'));
		mkdirSync(paths.canonicalAppPath, { recursive: true });
		mkdirSync(paths.applicationsAppPath, { recursive: true });
		const { calls, runner } = recording();

		installLocalApplicationBundle(paths, runner);

		expect(existsSync(paths.applicationsAppPath)).toBe(false);
		expect(calls).toEqual([
			{ command: 'ditto', args: [paths.canonicalAppPath, paths.applicationsAppPath] },
			{
				command: 'codesign',
				args: ['--force', '--deep', '--sign', '-', paths.applicationsAppPath],
			},
			{
				command: 'codesign',
				args: ['--verify', '--deep', '--strict', '--verbose=2', paths.applicationsAppPath],
			},
			{
				command:
					'/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister',
				args: ['-f', paths.applicationsAppPath],
			},
			{ command: 'mdimport', args: [paths.applicationsAppPath] },
		]);
	});

	it('removes the repo-local app bundle after installing', () => {
		const root = scratch();
		const paths = resolveMacOsBundlePaths(root);
		mkdirSync(paths.canonicalAppPath, { recursive: true });
		expect(pruneLocalInstallArtifacts(paths)).toEqual([paths.canonicalAppPath]);
		expect(existsSync(paths.canonicalAppPath)).toBe(false);
		expect(pruneLocalInstallArtifacts(paths)).toEqual([]);
	});
});

describe('host guards', () => {
	it('allows only Apple Silicon macOS hosts', () => {
		expect(() => assertSupportedMacOsHost('darwin', 'arm64')).not.toThrow();
		expect(() => assertSupportedMacOsHost('darwin', 'x64')).toThrow(
			"AudioBook Boss supports only native Apple Silicon macOS hosts. Refusing host architecture 'x64'.",
		);
		expect(() => assertSupportedMacOsHost('linux', 'x64')).toThrow(
			"Refusing host platform 'linux'",
		);
	});

	it('rejects non-arm64 slices in packaged binaries', () => {
		expect(findUnsupportedMacOsArchitectures('arm64')).toEqual([]);
		expect(findUnsupportedMacOsArchitectures('arm64 arm64e')).toEqual([]);
		expect(findUnsupportedMacOsArchitectures('x86_64 arm64')).toEqual(['x86_64']);
	});
});
