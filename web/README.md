# Axle documentation site

This Next.js App Router site provides a small landing page and renders the
language specification from the repository-level `docs/spec.md` source of
truth using MDX.

## Development

```sh
npm ci
npm run dev
```

Open <http://localhost:3000>. The `/docs` route reads `../docs/spec.md`.

Run `npm run lint` and `npm run build` before submitting website changes.
