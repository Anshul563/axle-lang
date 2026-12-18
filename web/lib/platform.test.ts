import assert from "node:assert/strict";
import test from "node:test";
import { detectPlatformFromSignals } from "./platform.ts";

test("detects Linux x86_64 as the supported release target", () => {
  const platform = detectPlatformFromSignals({
    platform: "Linux x86_64",
    userAgent: "Mozilla/5.0 (X11; Linux x86_64)",
  });
  assert.equal(platform.os, "linux");
  assert.equal(platform.arch, "x86_64");
  assert.equal(platform.supported, true);
  assert.equal(platform.target, "linux-x86_64-gnu");
  assert.equal(platform.label, "Linux x86_64");
});

test("detects Linux arm64 as unsupported", () => {
  const platform = detectPlatformFromSignals({
    platform: "Linux aarch64",
    userAgent: "Mozilla/5.0 (X11; Linux aarch64)",
  });
  assert.equal(platform.os, "linux");
  assert.equal(platform.arch, "arm64");
  assert.equal(platform.supported, false);
  assert.equal(platform.target, null);
});

test("uses high-entropy architecture hints when available", () => {
  const platform = detectPlatformFromSignals({
    platform: "Linux x86_64",
    userAgent: "Mozilla/5.0 (X11; Linux x86_64)",
    architecture: "arm",
    bitness: "64",
  });
  assert.equal(platform.arch, "arm64");
  assert.equal(platform.supported, false);
});

test("detects macOS and Windows as unsupported", () => {
  const mac = detectPlatformFromSignals({
    platform: "MacIntel",
    userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)",
  });
  assert.equal(mac.os, "macos");
  assert.equal(mac.supported, false);

  const windows = detectPlatformFromSignals({
    platform: "Win32",
    userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)",
  });
  assert.equal(windows.os, "windows");
  assert.equal(windows.supported, false);
});

test("treats iPadOS and Android as unsupported mobile platforms", () => {
  const ipad = detectPlatformFromSignals({
    platform: "MacIntel",
    userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)",
    touchPoints: 5,
  });
  assert.equal(ipad.os, "ios");
  assert.equal(ipad.supported, false);

  const android = detectPlatformFromSignals({
    platform: "Linux armv8l",
    userAgent: "Mozilla/5.0 (Linux; Android 14)",
  });
  assert.equal(android.os, "android");
  assert.equal(android.supported, false);
});

test("assumes the Linux x86_64 release when architecture is unknown", () => {
  const platform = detectPlatformFromSignals({
    platform: "Linux",
    userAgent: "Mozilla/5.0",
  });
  assert.equal(platform.arch, "unknown");
  assert.equal(platform.supported, true);
  assert.equal(platform.label, "Linux x86_64 (assumed)");
});

test("rejects unknown platforms", () => {
  const platform = detectPlatformFromSignals({});
  assert.equal(platform.os, "unknown");
  assert.equal(platform.supported, false);
  assert.equal(platform.label, "Unknown platform");
});
