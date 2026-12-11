import Image from "next/image";
import Link from "next/link";

export function SiteHeader() {
  return (
    <header className="site-header">
      <div className="site-header-inner">
        <Link aria-label="Axle home" className="brand" href="/">
          <Image alt="" height={36} priority src="/axle.svg" width={36} />
          <span>axle<span className="brand-period">.</span></span>
        </Link>
        <nav aria-label="Main navigation" className="main-nav">
          <Link href="/docs">Documentation</Link>
          <a href="https://github.com/Anshul563/axle-lang">GitHub</a>
          <a
            className="nav-release"
            href="https://github.com/Anshul563/axle-lang/releases/tag/v0.1.0"
          >
            Download v0.1.0 <span aria-hidden="true">↗</span>
          </a>
        </nav>
      </div>
    </header>
  );
}
