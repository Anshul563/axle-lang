import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { MDXRemote } from "next-mdx-remote/rsc";
import { DocsSidebar } from "@/components/docs-sidebar";

export const metadata = {
  title: "Language specification | Axle",
};

export default async function DocsPage() {
  const specPath = join(process.cwd(), "..", "docs", "spec.md");
  const source = await readFile(specPath, "utf8");

  return (
    <main className="mx-auto grid w-full max-w-6xl gap-10 px-6 py-12 md:grid-cols-[220px_minmax(0,1fr)]">
      <DocsSidebar />
      <article className="docs-content min-w-0">
        <MDXRemote source={source} />
      </article>
    </main>
  );
}
