export const RELEASE = {
  version: "0.1.0",
  tag: "v0.1.0",
  repository: "Anshul563/axle-lang",
  assets: {
    installer: "axle-installer.sh",
    linuxX86_64: "axle-0.1.0-linux-x86_64-gnu.tar.gz",
    checksums: "SHA256SUMS",
    manifest: "latest.txt",
  },
} as const;

export function releaseAssetUrl(asset: string): string {
  return `https://github.com/${RELEASE.repository}/releases/download/${RELEASE.tag}/${asset}`;
}

export function releasePageUrl(): string {
  return `https://github.com/${RELEASE.repository}/releases/tag/${RELEASE.tag}`;
}
