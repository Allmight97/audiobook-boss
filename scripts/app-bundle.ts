import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import path from 'node:path';

const REPO_ROOT = path.resolve(import.meta.dir, '..');
const IDENTITY_SOURCE = 'crates/abb-app/src/platform/identity.rs';
const APP_MANIFEST = 'crates/abb-app/Cargo.toml';

export const APP_BINARY = 'abb-app';
export const APP_ICON = 'crates/abb-app/icons/icon.icns';
export const INFO_PLIST_TEMPLATE = 'crates/abb-app/Info.plist';
export const FFMPEG_PROVENANCE = 'vendor/ffmpeg-sys-next-9.0.1/ABB-PROVENANCE.md';

export const LICENSE_RESOURCES: readonly (readonly [source: string, target: string])[] = [
	['vendor/faac-sys/upstream/COPYING', 'licenses/FAAC-LGPL-2.1.txt'],
	['vendor/faac-sys/ABB-PROVENANCE.md', 'licenses/FAAC-source.md'],
	['vendor/ffmpeg-sys-next-9.0.1/COPYING.LGPLv2.1', 'licenses/FFmpeg-LGPL-2.1.txt'],
	[FFMPEG_PROVENANCE, 'licenses/FFmpeg-source.md'],
	['vendor/opus/COPYING', 'licenses/Opus-BSD.txt'],
	['vendor/opus/ABB-PROVENANCE.md', 'licenses/Opus-source.md'],
];

export interface AppIdentity {
	identifier: string;
	productName: string;
}

function rustStringConst(source: string, name: string): string {
	const value = new RegExp(`pub const ${name}: &str = "([^"]+)";`).exec(source)?.[1];
	if (!value) throw new Error(`${IDENTITY_SOURCE} has no \`pub const ${name}: &str\`.`);
	return value;
}

const identitySource = readFileSync(path.join(REPO_ROOT, IDENTITY_SOURCE), 'utf8');
export const PRODUCT_NAME = rustStringConst(identitySource, 'PRODUCT_NAME');
export const PRODUCTION_IDENTIFIER = rustStringConst(identitySource, 'PRODUCTION_IDENTIFIER');

export function productionIdentity(): AppIdentity {
	return { identifier: PRODUCTION_IDENTIFIER, productName: PRODUCT_NAME };
}

export function developmentIdentityForRoot(root: string): AppIdentity {
	const checkoutId = createHash('sha256').update(root).digest('hex').slice(0, 12);
	return {
		identifier: `${PRODUCTION_IDENTIFIER}.dev.${checkoutId}`,
		productName: `${PRODUCT_NAME} Dev ${checkoutId.slice(0, 6)}`,
	};
}

export function developmentIdentity(repoRoot: string): AppIdentity {
	return developmentIdentityForRoot(realpathSync(repoRoot));
}

export function appVersion(repoRoot: string): string {
	const manifest = Bun.TOML.parse(readFileSync(path.join(repoRoot, APP_MANIFEST), 'utf8')) as {
		package?: { version?: unknown };
	};
	const version = manifest.package?.version;
	if (typeof version !== 'string') throw new Error(`${APP_MANIFEST} has no package.version.`);
	return version;
}

export function dmgFileName(productName: string, version: string): string {
	return `${productName}_${version}_aarch64.dmg`;
}

export function buildRevision(repoRoot: string): string {
	const git = (args: string[]) => spawnSync('git', args, { cwd: repoRoot, encoding: 'utf8' });
	const head = git(['rev-parse', 'HEAD']);
	const status = git(['status', '--porcelain']);
	if (head.status !== 0 || status.status !== 0) return 'unknown';
	const revision = head.stdout.trim().slice(0, 12);
	return status.stdout.trim() ? `${revision}-dirty` : revision;
}

if (import.meta.main) {
	const [command] = process.argv.slice(2);
	if (command !== 'product-name') {
		console.error('Usage: bun scripts/app-bundle.ts product-name');
		process.exit(2);
	}
	console.log(PRODUCT_NAME);
}
