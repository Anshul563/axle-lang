import Link from "next/link";

export default function Home() {
  return (
    <main className="mx-auto flex min-h-screen w-full max-w-5xl flex-col justify-center px-6 py-20">
      <p className="mb-4 font-mono text-sm text-cyan-700">A language for backend services</p>
      <h1 className="text-5xl font-semibold tracking-tight text-slate-950">Axle</h1>
      <p className="mt-6 max-w-2xl text-lg leading-8 text-slate-600">
        Axle aims for fast compilation, low runtime overhead, and native
        binaries. Its planned per-request memory arenas are designed to release
        request data together when a response is sent.
      </p>
      <Link
        className="mt-8 w-fit rounded-md bg-slate-950 px-5 py-3 font-medium text-white hover:bg-slate-700"
        href="/docs"
      >
        Read the language specification
      </Link>
      <p className="mt-12 text-sm text-slate-500">
        Early prototype — the compiler emits QBE IL, builds native binaries,
        and runs a growing language test suite.
      </p>
    </main>
  );
}
