"use client";

import Link from "next/link";
import { useEffect, useMemo, useState } from "react";
import {
  detectBrowserPlatform,
  detectPlatformFromSignals,
  type DetectedPlatform,
} from "@/lib/platform";
import { RELEASE, releaseAssetUrl, releasePageUrl } from "@/lib/releases";

const MANUAL_PLATFORMS: Record<string, DetectedPlatform> = {
  "linux-x86_64": {
    os: "linux",
    arch: "x86_64",
    supported: true,
    target: "linux-x86_64-gnu",
    label: "Linux x86_64",
  },
  "linux-arm64": {
    os: "linux",
    arch: "arm64",
    supported: false,
    target: null,
    label: "Linux arm64",
  },
  "macos-arm64": {
    os: "macos",
    arch: "arm64",
    supported: false,
    target: null,
    label: "macOS arm64",
  },
  "macos-x86_64": {
    os: "macos",
    arch: "x86_64",
    supported: false,
    target: null,
    label: "macOS x86_64",
  },
  "windows-x86_64": {
    os: "windows",
    arch: "x86_64",
    supported: false,
    target: null,
    label: "Windows x86_64",
  },
};

const MANUAL_OPTIONS = [
  { id: "auto", label: "Auto-detect my platform" },
  { id: "linux-x86_64", label: "Linux x86_64 (GNU)" },
  { id: "linux-arm64", label: "Linux arm64" },
  { id: "macos-arm64", label: "macOS Apple Silicon" },
  { id: "macos-x86_64", label: "macOS Intel" },
  { id: "windows-x86_64", label: "Windows x86_64" },
];

const installerUrl = releaseAssetUrl(RELEASE.assets.installer);
const archiveUrl = releaseAssetUrl(RELEASE.assets.linuxX86_64);
const checksumsUrl = releaseAssetUrl(RELEASE.assets.checksums);
const releaseUrl = releasePageUrl();

const guiInstallCommands = [
  "chmod +x ~/Downloads/axle-installer.sh",
  "~/Downloads/axle-installer.sh --gui",
];

const cliInstallCommands = [
  `curl -fsSL ${installerUrl} -o axle-installer.sh`,
  "chmod +x axle-installer.sh",
  "./axle-installer.sh --cli --yes",
];

export function DownloadPanel() {
  const [detected, setDetected] = useState<DetectedPlatform | null>(null);
  const [manual, setManual] = useState("auto");

  useEffect(() => {
    let active = true;
    detectBrowserPlatform().then((platform) => {
      if (active) {
        setDetected(platform);
      }
    });
    return () => {
      active = false;
    };
  }, []);

  const platform = useMemo(() => {
    if (manual !== "auto") {
      return MANUAL_PLATFORMS[manual] ?? detectPlatformFromSignals({});
    }
    return detected;
  }, [detected, manual]);

  const detectedLabel = detected?.label ?? "detecting…";

  return (
    <main className="download-page">
      <section className="download-hero">
        <div className="download-hero-inner">
          <p className="eyebrow">
            <span className="status-dot" /> Download Axle
          </p>
          <h1>Get Axle for<br />your platform.</h1>
          <p className="download-hero-copy">
            Download the installer for your operating system. The installer
            checks the official release, verifies its checksum, and sets up{" "}
            <code>axle</code> on your PATH with a graphical wizard or terminal
            fallback.
          </p>
          <div className="download-detected-row">
            <span className="download-detected-label">Detected platform</span>
            <strong>{detectedLabel}</strong>
            <label className="download-platform-select">
              <span className="sr-only">Choose platform</span>
              <select
                aria-label="Choose platform"
                onChange={(event) => setManual(event.target.value)}
                value={manual}
              >
                {MANUAL_OPTIONS.map((option) => (
                  <option key={option.id} value={option.id}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
        </div>
      </section>

      <section className="download-body">
        {platform === null ? (
          <div className="download-card download-card-loading">
            <p className="section-kicker">DETECTING PLATFORM</p>
            <h2>Checking your operating system…</h2>
            <p>
              The Linux x86_64 installer is available now. If detection takes
              too long, choose your platform above.
            </p>
          </div>
        ) : platform.supported ? (
          <div className="download-card download-card-available">
            <div className="download-card-heading">
              <div>
                <p className="section-kicker">RECOMMENDED DOWNLOAD</p>
                <h2>Axle {RELEASE.version} for Linux x86_64</h2>
              </div>
              <span className="download-badge">Available now</span>
            </div>
            <p className="download-card-copy">
              The Linux installer detects your system, downloads the official
              archive from GitHub, verifies its SHA-256 checksum, and installs{" "}
              <code>axle</code> to <code>~/.local/bin</code>. When a desktop
              dialog tool such as <code>zenity</code> or <code>kdialog</code> is
              available, it opens a graphical setup wizard.
            </p>
            <div className="download-actions">
              <a className="button button-lime" href={installerUrl}>
                Download GUI installer <span aria-hidden="true">↓</span>
              </a>
              <a className="button button-ink-outline" href={archiveUrl}>
                Download CLI tarball <span aria-hidden="true">↓</span>
              </a>
            </div>
            <div className="download-instructions">
              <div>
                <p className="download-step-label">After downloading</p>
                <pre>
                  <code>{guiInstallCommands.join("\n")}</code>
                </pre>
              </div>
              <div>
                <p className="download-step-label">What you get</p>
                <ul className="download-checklist">
                  <li>Graphical setup wizard with CLI fallback</li>
                  <li>Output executable installed and PATH configured</li>
                  <li>SHA-256 verification before installation</li>
                  <li>QBE and C compiler status check for native builds</li>
                </ul>
              </div>
            </div>
            <p className="download-fineprint">
              Prefer the terminal? Run the installer with <code>--cli</code>.{" "}
              <a href={checksumsUrl}>SHA256SUMS</a> ·{" "}
              <a href={releaseUrl}>Release notes</a> ·{" "}
              <Link href="/docs/installation">Installation guide</Link>
            </p>
          </div>
        ) : (
          <div className="download-card download-card-unsupported">
            <div className="download-card-heading">
              <div>
                <p className="section-kicker">PLATFORM NOT YET SUPPORTED</p>
                <h2>Axle {RELEASE.version} is not available for {platform.label} yet.</h2>
              </div>
              <span className="download-badge download-badge-muted">Linux x86_64 only</span>
            </div>
            <p className="download-card-copy">
              Prebuilt Axle releases currently target Linux x86_64
              (GNU/Linux). Windows and macOS installers are not part of the
              v{RELEASE.version} release. You can still use the download below
              on a Linux x86_64 machine or build the compiler from source.
            </p>
            <div className="download-actions">
              <a className="button button-ink" href={installerUrl}>
                Download for Linux x86_64 <span aria-hidden="true">↓</span>
              </a>
              <a
                className="button button-ink-outline"
                href={`https://github.com/${RELEASE.repository}#quick-start`}
              >
                Build from source <span aria-hidden="true">↗</span>
              </a>
            </div>
            <p className="download-fineprint">
              See the <Link href="/docs/installation">installation guide</Link>{" "}
              for source-build requirements and platform support.
            </p>
          </div>
        )}

        <section className="download-section" aria-labelledby="platform-support">
          <div className="download-section-heading">
            <p className="section-kicker">SUPPORTED PLATFORMS</p>
            <h2 id="platform-support">Release availability</h2>
          </div>
          <div className="download-table-wrap">
            <table className="download-table">
              <thead>
                <tr>
                  <th>Platform</th>
                  <th>Prebuilt package</th>
                  <th>Status</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td>Linux x86_64 (GNU)</td>
                  <td>GUI installer script, CLI tarball</td>
                  <td><span className="download-status available">Available</span></td>
                </tr>
                <tr>
                  <td>Linux arm64</td>
                  <td>—</td>
                  <td><span className="download-status">Not yet</span></td>
                </tr>
                <tr>
                  <td>macOS Apple Silicon / Intel</td>
                  <td>—</td>
                  <td><span className="download-status">Not yet</span></td>
                </tr>
                <tr>
                  <td>Windows x86_64</td>
                  <td>—</td>
                  <td><span className="download-status">Not yet</span></td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>

        <section className="download-section download-terminal-section" aria-labelledby="terminal-install">
          <div className="download-section-heading">
            <p className="section-kicker">TERMINAL / AUTOMATION</p>
            <h2 id="terminal-install">Install from the command line</h2>
          </div>
          <div className="download-terminal-grid">
            <div>
              <p className="download-card-copy">
                The same installer works without a desktop session. It defaults
                to the latest release, installs to <code>~/.local/bin</code>,
                and updates your shell profile. Pass <code>--version</code>,{" "}
                <code>--prefix</code>, or <code>--no-path</code> to customize
                it.
              </p>
              <pre className="download-code">
                <code>{cliInstallCommands.join("\n")}</code>
              </pre>
            </div>
            <div className="download-note-card">
              <p className="download-step-label">Native build tools</p>
              <p>
                <code>axle check</code> works with the compiler alone. Building
                and running programs with <code>axle build</code> requires{" "}
                <code>qbe</code> and a C compiler such as <code>cc</code>. On
                Ubuntu or Debian:
              </p>
              <pre>
                <code>sudo apt update &amp;&amp; sudo apt install qbe build-essential</code>
              </pre>
            </div>
          </div>
        </section>
      </section>
    </main>
  );
}
