import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { FFMPEG_PROVENANCE, LICENSE_RESOURCES, PRODUCT_NAME } from './app-bundle';

const HELP = `Usage: bun scripts/check-bundled-licenses.ts [app-path]

Checks that the built app ships every license file in LICENSE_RESOURCES
(scripts/app-bundle.ts), byte for byte, and that the FFmpeg notice names the
pinned commit. With no app path, checks
target/release/bundle/macos/${PRODUCT_NAME}.app.`;

type Resources = readonly (readonly [source: string, target: string])[];

export function bundleResourceProblems(
	resources: Resources,
	repoRoot: string,
	resourcesDir: string,
): string[] {
	return resources.flatMap(([source, target]) => {
		const shipped = path.join(resourcesDir, target);
		if (!existsSync(shipped)) return [`${target} is missing (from ${source})`];
		const expected = readFileSync(path.join(repoRoot, source));
		return readFileSync(shipped).equals(expected) ? [] : [`${target} differs from ${source}`];
	});
}

export function ffmpegNoticeProblem(
	resources: Resources,
	resourcesDir: string,
	revision: string,
): string | undefined {
	const target = resources.find(([source]) => source === FFMPEG_PROVENANCE)?.[1];
	if (!target) return `LICENSE_RESOURCES ships no ${FFMPEG_PROVENANCE}`;
	const shipped = path.join(resourcesDir, target);
	if (!existsSync(shipped)) return undefined;
	return readFileSync(shipped, 'utf8').includes(revision)
		? undefined
		: `${target} does not name the pinned FFmpeg commit ${revision}`;
}

function bundledLicenseProblems(repoRoot: string, app: string): string[] {
	const resourcesDir = path.join(app, 'Contents/Resources');
	const revision = readFileSync(
		path.join(repoRoot, path.dirname(FFMPEG_PROVENANCE), 'ffmpeg-revision'),
		'utf8',
	).trim();
	return [
		...bundleResourceProblems(LICENSE_RESOURCES, repoRoot, resourcesDir),
		ffmpegNoticeProblem(LICENSE_RESOURCES, resourcesDir, revision),
	].filter((problem) => problem !== undefined);
}

function main(): void {
	if (process.argv.includes('--help') || process.argv.includes('-h')) {
		console.log(HELP);
		return;
	}
	const repoRoot = path.resolve(import.meta.dirname, '..');
	const app = process.argv[2]
		? path.resolve(process.argv[2])
		: path.join(repoRoot, 'target/release/bundle/macos', `${PRODUCT_NAME}.app`);
	if (!existsSync(app)) throw new Error(`No app bundle at ${app}. Fix: run bun run app:build.`);
	const problems = bundledLicenseProblems(repoRoot, app);
	if (problems.length > 0) {
		throw new Error(`${app} does not ship its license notices:\n- ${problems.join('\n- ')}`);
	}
	console.log(`Licenses in ${app} match LICENSE_RESOURCES (${LICENSE_RESOURCES.length} files).`);
}

if (import.meta.main) {
	try {
		main();
	} catch (error) {
		console.error(`Error: ${error instanceof Error ? error.message : String(error)}`);
		process.exit(1);
	}
}
