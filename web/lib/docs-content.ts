import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { getDocPage } from "@/lib/docs";

export async function readDocSource(slug: string): Promise<string> {
  if (!getDocPage(slug)) {
    throw new Error(`Unknown documentation page "${slug}".`);
  }

  const sourcePath =
    slug === "language"
      ? join(process.cwd(), "..", "docs", "spec.md")
      : slug === "roadmap"
        ? join(process.cwd(), "..", "docs", "roadmap.md")
        : join(process.cwd(), "content", "docs", `${slug}.md`);

  try {
    return await readFile(sourcePath, "utf8");
  } catch (error) {
    throw new Error(`Could not load documentation page "${slug}".`, {
      cause: error,
    });
  }
}
