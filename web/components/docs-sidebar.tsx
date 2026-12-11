"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useMemo, useState } from "react";
import { docGroups } from "@/lib/docs";

export function DocsSidebar() {
  const pathname = usePathname();
  const [query, setQuery] = useState("");
  const normalizedQuery = query.trim().toLowerCase();
  const visibleGroups = useMemo(
    () =>
      docGroups
        .map((group) => ({
          ...group,
          pages: group.pages.filter((page) =>
            `${page.title} ${page.description} ${page.section}`
              .toLowerCase()
              .includes(normalizedQuery),
          ),
        }))
        .filter((group) => group.pages.length > 0),
    [normalizedQuery],
  );
  const showOverview =
    !normalizedQuery ||
    "documentation overview start here".includes(normalizedQuery);

  return (
    <aside className="docs-sidebar">
      <label className="docs-search-label" htmlFor="docs-search">
        FIND A GUIDE
      </label>
      <input
        autoComplete="off"
        className="docs-search"
        id="docs-search"
        onChange={(event) => setQuery(event.target.value)}
        placeholder="Filter documentation"
        type="search"
        value={query}
      />
      <nav aria-label="Documentation">
        {showOverview && (
          <Link
            aria-current={pathname === "/docs" ? "page" : undefined}
            className={`sidebar-link${pathname === "/docs" ? " active" : ""}`}
            href="/docs"
          >
            Documentation overview
          </Link>
        )}
        {visibleGroups.map((group) => (
          <div className="docs-nav-group" key={group.title}>
            <p className="sidebar-label">{group.title}</p>
            {group.pages.map((page) => {
              const href = `/docs/${page.slug}`;
              const active = pathname === href;
              return (
                <Link
                  aria-current={active ? "page" : undefined}
                  className={`sidebar-link${active ? " active" : ""}`}
                  href={href}
                  key={page.slug}
                >
                  {page.title}
                </Link>
              );
            })}
          </div>
        ))}
        {visibleGroups.length === 0 && !showOverview && (
          <p className="docs-search-empty">No guides match that search.</p>
        )}
      </nav>
    </aside>
  );
}
