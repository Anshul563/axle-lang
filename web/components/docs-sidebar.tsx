import Link from "next/link";

export function DocsSidebar() {
  return (
    <aside className="h-fit border-b border-slate-200 pb-6 md:sticky md:top-8 md:border-b-0 md:border-r md:pb-0 md:pr-6">
      <p className="mb-3 text-xs font-semibold uppercase tracking-wide text-slate-500">
        Documentation
      </p>
      <nav aria-label="Documentation">
        <Link
          className="block rounded px-3 py-2 text-sm font-medium text-slate-900 hover:bg-slate-100"
          href="/docs"
        >
          Language specification
        </Link>
        <span className="mt-1 block px-3 py-2 text-sm text-slate-400">
          Design notes (planned)
        </span>
      </nav>
    </aside>
  );
}
