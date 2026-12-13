import path from 'node:path';

import {
	assertSupportedMacOsHost,
	buildApp,
	installLocalApplicationBundle,
	parseBuildArgs,
	pruneLocalInstallArtifacts,
	resolveMacOsBundlePaths,
	verifyMacOsBundle,
} from './build-app';

function main(): void {
	assertSupportedMacOsHost();

	const repoRoot = path.resolve(import.meta.dir, '..');
	const skipBuild = process.argv.slice(2).includes('--skip-build');
	const bundlePaths = skipBuild
		? resolveMacOsBundlePaths(repoRoot)
		: buildApp(repoRoot, parseBuildArgs(['--bundles', 'app']));

	verifyMacOsBundle(bundlePaths);
	installLocalApplicationBundle(bundlePaths);

	console.log(`Installed local app bundle: ${bundlePaths.applicationsAppPath}`);

	const removedPaths = pruneLocalInstallArtifacts(bundlePaths);
	if (removedPaths.length > 0) {
		console.log(`Removed local build install artifacts: ${removedPaths.join(', ')}`);
	}
}

if (import.meta.main) {
	main();
}
