import Link from "next/link";

const example = `fn add(a: int, b: int) -> int {
    return a + b;
}

fn main() -> int {
    let result = add(20, 22);
    print(result);
    return 0;
}`;

export default function Home() {
  return (
    <main>
      <section className="hero">
        <div className="hero-grid">
          <div className="hero-copy">
            <p className="eyebrow"><span className="status-dot" /> Axle compiler · v0.1.0</p>
            <h1>A language built<br />for <span>what&apos;s next.</span></h1>
            <p className="hero-description">
              A small, compiled language for backend services. Clear syntax,
              native executables, and a runtime designed around request-scoped
              memory.
            </p>
            <div className="hero-actions">
              <Link className="button button-lime" href="/docs">
                Explore the language <span aria-hidden="true">→</span>
              </Link>
              <a
                className="button button-outline"
                href="https://github.com/Anshul563/axle-lang/releases/tag/v0.1.0"
              >
                Get the Linux release
              </a>
            </div>
            <p className="hero-footnote">Early prototype · Linux x86_64 release</p>
          </div>

          <div aria-label="Axle code example" className="code-window">
            <div className="code-window-bar">
              <span className="code-file"><span className="file-mark">A</span> hello.axl</span>
              <span className="code-language">AXLE</span>
            </div>
            <pre><code>{example}</code></pre>
            <div className="code-window-output">
              <span className="output-label">OUTPUT</span>
              <span>42</span>
              <span className="output-success">process finished · exit 0</span>
            </div>
          </div>
        </div>
        <div className="hero-index" aria-hidden="true">01 / AXLE LANGUAGE</div>
      </section>

      <section className="principles section-wrap" aria-labelledby="principles-title">
        <div className="section-heading">
          <p className="section-kicker">WHY AXLE</p>
          <h2 id="principles-title">Small by design.<br />Ready to grow.</h2>
        </div>
        <div className="principle-list">
          <article className="principle">
            <span className="principle-number">01</span>
            <div>
              <h3>Native output</h3>
              <p>Compile Axle programs into native executables through the QBE backend.</p>
            </div>
            <span className="principle-arrow" aria-hidden="true">↗</span>
          </article>
          <article className="principle">
            <span className="principle-number">02</span>
            <div>
              <h3>Fast, focused tooling</h3>
              <p>A lightweight Rust compiler with straightforward checks and a growing test suite.</p>
            </div>
            <span className="principle-arrow" aria-hidden="true">↗</span>
          </article>
          <article className="principle">
            <span className="principle-number">03</span>
            <div>
              <h3>Request-first runtime</h3>
              <p>Per-request arenas are part of the design direction; the language is still an early prototype.</p>
            </div>
            <span className="principle-arrow" aria-hidden="true">↗</span>
          </article>
        </div>
      </section>

      <section className="getting-started">
        <div className="getting-started-inner">
          <div>
            <p className="section-kicker">GET STARTED</p>
            <h2>Make something<br />real with Axle.</h2>
            <p className="getting-description">
              Start with the language spec, then install the Linux compiler and
              build your first native program.
            </p>
            <Link className="text-link" href="/docs">
              Read the language specification <span aria-hidden="true">→</span>
            </Link>
          </div>
          <div className="terminal-card">
            <div className="terminal-heading"><span /> <span /> <span /> <label>TERMINAL</label></div>
            <pre><code><span className="terminal-prompt">$</span> axle check hello.axl{"\n"}<span className="terminal-muted">Type check passed</span>{"\n\n"}<span className="terminal-prompt">$</span> axle build hello.axl{"\n"}<span className="terminal-muted">Built hello</span></code></pre>
          </div>
        </div>
      </section>

      <footer className="site-footer">
        <span>AXLE LANGUAGE · OPEN SOURCE</span>
        <span>Built for the backend.</span>
      </footer>
    </main>
  );
}
