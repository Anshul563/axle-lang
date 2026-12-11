export type DocPage = {
  slug: string;
  title: string;
  description: string;
  section: string;
};

export const docGroups: { title: string; pages: DocPage[] }[] = [
  {
    title: "GET STARTED",
    pages: [
      {
        slug: "installation",
        title: "Install Axle",
        description: "Install the Linux compiler and its native build tools.",
        section: "GET STARTED",
      },
      {
        slug: "first-program",
        title: "Your first program",
        description: "Check, build, and run a small Axle program.",
        section: "GET STARTED",
      },
    ],
  },
  {
    title: "LANGUAGE",
    pages: [
      {
        slug: "language",
        title: "Language reference",
        description: "Types, syntax, semantics, and examples.",
        section: "LANGUAGE",
      },
      {
        slug: "packages",
        title: "Modules and packages",
        description: "Organize source files and use local dependencies.",
        section: "LANGUAGE",
      },
    ],
  },
  {
    title: "RUNTIME",
    pages: [
      {
        slug: "memory",
        title: "Memory and ownership",
        description: "Understand arenas, lifetimes, and host integration.",
        section: "RUNTIME",
      },
      {
        slug: "async",
        title: "Async and tasks",
        description: "Use Axle's cooperative task scheduler.",
        section: "RUNTIME",
      },
      {
        slug: "builtins",
        title: "Runtime built-ins",
        description: "Use strings, collections, JSON, logging, and time APIs.",
        section: "RUNTIME",
      },
      {
        slug: "http",
        title: "HTTP services",
        description: "Create a router, handle requests, and run a server.",
        section: "RUNTIME",
      },
    ],
  },
  {
    title: "TOOLING",
    pages: [
      {
        slug: "cli",
        title: "CLI reference",
        description: "Commands, output files, tests, and compiler options.",
        section: "TOOLING",
      },
      {
        slug: "editor",
        title: "Editor support",
        description: "Use the VS Code extension and source debugging.",
        section: "TOOLING",
      },
    ],
  },
  {
    title: "PROJECT",
    pages: [
      {
        slug: "roadmap",
        title: "Project status",
        description: "Implemented phases, limitations, and planned work.",
        section: "PROJECT",
      },
    ],
  },
];

export const docPages = docGroups.flatMap((group) => group.pages);

export function getDocPage(slug: string): DocPage | undefined {
  return docPages.find((page) => page.slug === slug);
}
