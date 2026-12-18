import type { Metadata } from "next";
import { DownloadPanel } from "@/components/download-panel";
import { RELEASE } from "@/lib/releases";

export const metadata: Metadata = {
  title: "Download",
  description: `Download the Axle ${RELEASE.version} compiler for Linux x86_64.`,
  alternates: {
    canonical: "/download",
  },
};

export default function DownloadPage() {
  return <DownloadPanel />;
}
