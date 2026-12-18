export type OperatingSystem =
  | "linux"
  | "macos"
  | "windows"
  | "android"
  | "ios"
  | "unknown";

export type CpuArchitecture = "x86_64" | "arm64" | "other" | "unknown";

export type PlatformSignals = {
  platform?: string;
  userAgent?: string;
  architecture?: string;
  bitness?: string;
  touchPoints?: number;
};

export type DetectedPlatform = {
  os: OperatingSystem;
  arch: CpuArchitecture;
  supported: boolean;
  target: string | null;
  label: string;
};

export type BrowserPlatformNavigator = {
  platform?: string;
  userAgent?: string;
  maxTouchPoints?: number;
  userAgentData?: {
    platform?: string;
    getHighEntropyValues?: (
      hints: string[],
    ) => Promise<{ architecture?: string; bitness?: string }>;
  };
};

const OS_LABELS: Record<OperatingSystem, string> = {
  linux: "Linux",
  macos: "macOS",
  windows: "Windows",
  android: "Android",
  ios: "iOS / iPadOS",
  unknown: "Unknown platform",
};

function detectOs(platform: string, userAgent: string, touchPoints: number): OperatingSystem {
  if (platform.includes("android") || userAgent.includes("android")) {
    return "android";
  }
  if (
    /iphone|ipad|ipod/.test(userAgent) ||
    (platform === "macintel" && touchPoints > 1)
  ) {
    return "ios";
  }
  if (platform.includes("win") || userAgent.includes("windows")) {
    return "windows";
  }
  if (
    platform.includes("mac") ||
    userAgent.includes("mac os x") ||
    userAgent.includes("macintosh")
  ) {
    return "macos";
  }
  if (
    platform.includes("linux") ||
    platform.includes("x11") ||
    userAgent.includes("linux") ||
    userAgent.includes("x11")
  ) {
    return "linux";
  }
  return "unknown";
}

function detectArch(
  platform: string,
  userAgent: string,
  architecture: string,
  bitness: string,
): CpuArchitecture {
  const signals = `${platform} ${userAgent}`;
  if (
    /\b(arm64|aarch64|armv8)\b/.test(signals) ||
    (architecture === "arm" && bitness !== "32")
  ) {
    return "arm64";
  }
  if (
    /\b(x86_64|x86-64|amd64|x64|win64|wow64)\b/.test(signals) ||
    (architecture === "x86" && bitness === "64")
  ) {
    return "x86_64";
  }
  if (
    /\b(x86|i[3-6]86|armv7l|armhf|ppc64le|riscv64|s390x)\b/.test(signals) ||
    architecture === "arm"
  ) {
    return "other";
  }
  return "unknown";
}

export function detectPlatformFromSignals(signals: PlatformSignals): DetectedPlatform {
  const platform = (signals.platform ?? "").trim().toLowerCase();
  const userAgent = (signals.userAgent ?? "").trim().toLowerCase();
  const architecture = (signals.architecture ?? "").trim().toLowerCase();
  const bitness = (signals.bitness ?? "").trim().toLowerCase();
  const os = detectOs(platform, userAgent, signals.touchPoints ?? 0);
  const arch = detectArch(platform, userAgent, architecture, bitness);
  const supported = os === "linux" && (arch === "x86_64" || arch === "unknown");
  const target = supported ? "linux-x86_64-gnu" : null;
  const archLabel =
    arch === "x86_64"
      ? "x86_64"
      : arch === "arm64"
        ? "arm64"
        : arch === "other"
          ? "unsupported architecture"
          : os === "linux"
            ? "x86_64 (assumed)"
            : null;
  const label = archLabel ? `${OS_LABELS[os]} ${archLabel}` : OS_LABELS[os];

  return { os, arch, supported, target, label };
}

export async function detectBrowserPlatform(): Promise<DetectedPlatform> {
  if (typeof window === "undefined") {
    return detectPlatformFromSignals({});
  }
  const navigator = window.navigator as unknown as BrowserPlatformNavigator;
  let architecture: string | undefined;
  let bitness: string | undefined;
  if (navigator.userAgentData?.getHighEntropyValues) {
    try {
      const values = await navigator.userAgentData.getHighEntropyValues([
        "architecture",
        "bitness",
      ]);
      architecture = values.architecture;
      bitness = values.bitness;
    } catch {
      // High-entropy hints are optional; fall back to platform and userAgent.
    }
  }
  return detectPlatformFromSignals({
    platform: navigator.userAgentData?.platform || navigator.platform,
    userAgent: navigator.userAgent,
    architecture,
    bitness,
    touchPoints: navigator.maxTouchPoints,
  });
}
