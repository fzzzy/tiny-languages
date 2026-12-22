"""Print Lambda Town-style coverage tables (Guest Programs + Rust Implementation)
and build the combined static HTML site at `coverage/site/`:
  - `coverage/site/index.html` — unified landing page with top anchor links to
    BOTH Guest Program Coverage (shown first!) and Rust Implementation Coverage,
    with clickable per-file source-highlighted views for every guest program and
    every Rust source file!
"""

import html
import json
import os
import shutil
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COV_DIR = ROOT / "coverage"
RUST_JSON = COV_DIR / "coverage-summary.json"
RUST_HTML_SRC = COV_DIR / "html"
GUEST_JSON = COV_DIR / "guest-coverage.json"
SITE_DIR = COV_DIR / "site"


def slug_for(rel_path: str) -> str:
    return rel_path.replace("/", "__").replace(".", "_") + ".html"


def badge_class(pct: float) -> str:
    if pct >= 85.0:
        return "cov-hi"
    if pct >= 60.0:
        return "cov-mid"
    return "cov-lo"


CSS = """
:root {
  color-scheme: light dark;
  --bg: #f8fafc;
  --panel: #ffffff;
  --ink: #0f172a;
  --muted: #475569;
  --border: #cbd5e1;
  --accent: #1d4ed8;
  --hi-bg: #dcfce7;
  --hi-ink: #14532d;
  --mid-bg: #fef9c3;
  --mid-ink: #713f12;
  --lo-bg: #fee2e2;
  --lo-ink: #7f1d1d;
  --code-bg: #ffffff;
}
@media (prefers-color-scheme: dark) {
  :root {
    --bg: #0f172a;
    --panel: #1e293b;
    --ink: #f1f5f9;
    --muted: #94a3b8;
    --border: #334155;
    --accent: #60a5fa;
    --hi-bg: #14532d;
    --hi-ink: #dcfce7;
    --mid-bg: #713f12;
    --mid-ink: #fef9c3;
    --lo-bg: #7f1d1d;
    --lo-ink: #fee2e2;
    --code-bg: #0b1220;
  }
}
body {
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  background: var(--bg);
  color: var(--ink);
  margin: 0;
  padding: 24px 32px 64px;
  line-height: 1.45;
}
.topbar {
  position: sticky;
  top: 0;
  z-index: 10;
  background: var(--panel);
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 12px 18px;
  margin-bottom: 24px;
  display: flex;
  flex-wrap: wrap;
  gap: 14px;
  align-items: center;
  justify-content: space-between;
  box-shadow: 0 2px 10px rgba(0,0,0,.06);
}
.topbar h1 { font-size: 1.15rem; margin: 0; }
.nav-links { display: flex; flex-wrap: wrap; gap: 10px; }
.nav-links a {
  display: inline-block;
  padding: 6px 12px;
  border-radius: 6px;
  border: 1px solid var(--border);
  text-decoration: none;
  color: var(--accent);
  font-weight: 600;
  font-size: 0.92rem;
}
.nav-links a:hover { background: var(--bg); }
.meta { color: var(--muted); font-size: 0.9rem; margin: 4px 0 18px; }
section {
  background: var(--panel);
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 18px 22px;
  margin-bottom: 28px;
}
h2 { margin: 0 0 6px; font-size: 1.25rem; }
table {
  width: 100%;
  border-collapse: collapse;
  font-size: 0.92rem;
  margin-top: 10px;
}
th, td {
  text-align: left;
  padding: 7px 10px;
  border-bottom: 1px solid var(--border);
}
th { color: var(--muted); font-weight: 600; }
td.num, th.num { text-align: right; font-variant-numeric: tabular-nums; }
tr.total td { font-weight: 700; border-top: 2px solid var(--border); }
a { color: var(--accent); }
.cov-hi { background: var(--hi-bg); color: var(--hi-ink); font-weight: 600; }
.cov-mid { background: var(--mid-bg); color: var(--mid-ink); font-weight: 600; }
.cov-lo { background: var(--lo-bg); color: var(--lo-ink); font-weight: 600; }
.src-table { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.85rem; }
.src-table td { padding: 1px 8px; border-bottom: none; white-space: pre; }
.src-table td.ln { color: var(--muted); text-align: right; width: 48px; user-select: none; }
.src-table td.hits { text-align: right; width: 72px; color: var(--muted); }
.src-table tr.hit { background: var(--hi-bg); color: var(--hi-ink); }
.src-table tr.miss { background: var(--lo-bg); color: var(--lo-ink); }
"""


def write_guest_file_page(dest_dir: Path, entry: dict) -> str:
    slug = slug_for(entry["path"])
    line_hits = {int(k): int(v) for k, v in entry["line_hits"].items()}
    lines = entry["source"].splitlines()

    rows_html = []
    for idx, text in enumerate(lines, start=1):
        if idx in line_hits:
            hits = line_hits[idx]
            cls = "hit" if hits > 0 else "miss"
            hits_str = f"{hits:,}"
        else:
            cls = ""
            hits_str = ""
        rows_html.append(
            f'<tr class="{cls}"><td class="ln">{idx}</td>'
            f'<td class="hits">{hits_str}</td>'
            f"<td>{html.escape(text)}</td></tr>"
        )

    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{html.escape(entry["path"])} — Guest Source Coverage</title>
<style>{CSS}</style>
</head>
<body>
<div class="topbar">
  <h1>{html.escape(entry["path"])}</h1>
  <div class="nav-links">
    <a href="../index.html#guest-coverage">&larr; Guest Coverage</a>
    <a href="../index.html#rust-coverage">Rust Coverage</a>
    <a href="../rust/index.html">Full llvm-cov HTML</a>
  </div>
</div>
<section>
  <h2>{html.escape(entry["language"])} &middot; {entry["percent"]:.2f}% lines ({entry["covered"]}/{entry["total"]})</h2>
  <p class="meta">Executed VM instructions: {entry["executed_instrs"]:,} (traced via <code>execution_tape</code> <code>TraceMask::INSTR</code> + <code>SourceMap</code>). Green = executed line, red = executable line not reached by this run.</p>
  <table class="src-table">
    <thead><tr><th class="ln">Line</th><th class="hits">Hits</th><th>Source</th></tr></thead>
    <tbody>
      {"".join(rows_html)}
    </tbody>
  </table>
</section>
</body>
</html>
"""
    (dest_dir / slug).write_text(page)
    return f"guest/{slug}"


def print_guest_table(guest_files: list[dict]) -> None:
    name_w = max(len("All guest files"), *(len(f["path"]) for f in guest_files))

    def row(name: str, pct: str, frac: str, instrs: str) -> str:
        return f"{name:<{name_w}} | {pct:>7} | {frac:>11} | {instrs:>12}"

    bar = "-" * len(row("", "", "", ""))
    print("Guest program source coverage (execution_tape TraceMask::INSTR + SourceMap)")
    print(bar)
    print(row("Guest File", "% Lines", "Covered/Tot", "VM Instrs"))
    print(bar)
    tot_cov = 0
    tot_all = 0
    tot_ins = 0
    for f in guest_files:
        tot_cov += f["covered"]
        tot_all += f["total"]
        tot_ins += f["executed_instrs"]
        print(
            row(
                f["path"],
                f"{f['percent']:.2f}",
                f"{f['covered']}/{f['total']}",
                f"{f['executed_instrs']:,}",
            )
        )
    print(bar)
    tot_pct = (tot_cov * 100.0 / tot_all) if tot_all else 100.0
    print(row("All guest files", f"{tot_pct:.2f}", f"{tot_cov}/{tot_all}", f"{tot_ins:,}"))
    print(bar)


def print_rust_table(rust_rows: list[tuple], tot_l: dict, tot_r: dict) -> None:
    name_w = max(len("All Rust files"), *(len(r[0]) for r in rust_rows))

    def row(name: str, lpct: str, lfrac: str, rpct: str, rfrac: str) -> str:
        return f"{name:<{name_w}} | {lpct:>7} | {lfrac:>11} | {rpct:>9} | {rfrac:>11}"

    bar = "-" * len(row("", "", "", "", ""))
    print("\nRust implementation coverage (cargo llvm-cov --workspace)")
    print(bar)
    print(row("Rust File", "% Lines", "Covered/Tot", "% Regions", "Covered/Tot"))
    print(bar)
    for rel, lpct, lfrac, rpct, rfrac, _ in rust_rows:
        print(row(rel, f"{lpct:.2f}", lfrac, f"{rpct:.2f}", rfrac))
    print(bar)
    print(
        row(
            "All Rust files",
            f"{tot_l['percent']:.2f}",
            f"{tot_l['covered']}/{tot_l['count']}",
            f"{tot_r['percent']:.2f}",
            f"{tot_r['covered']}/{tot_r['count']}",
        )
    )
    print(bar)


def main() -> int:
    if not RUST_JSON.exists():
        print(f"error: {RUST_JSON} not found; run `make coverage` first", file=sys.stderr)
        return 1
    if not GUEST_JSON.exists():
        print(f"error: {GUEST_JSON} not found; run `make coverage` first", file=sys.stderr)
        return 1

    guest_data = json.loads(GUEST_JSON.read_text())
    guest_files = guest_data["files"]

    rust_raw = json.loads(RUST_JSON.read_text())
    rust_data = rust_raw["data"][0]

    # Prepare clean `coverage/site/` with `guest/` and `rust/` subdirectories!
    if SITE_DIR.exists():
        shutil.rmtree(SITE_DIR)
    guest_dir = SITE_DIR / "guest"
    rust_dir = SITE_DIR / "rust"
    guest_dir.mkdir(parents=True, exist_ok=True)
    if RUST_HTML_SRC.exists():
        shutil.copytree(RUST_HTML_SRC, rust_dir)

    # Generate per-file HTML for each guest program
    guest_rows_html = []
    tot_g_cov = 0
    tot_g_all = 0
    tot_g_ins = 0
    for f in guest_files:
        href = write_guest_file_page(guest_dir, f)
        tot_g_cov += f["covered"]
        tot_g_all += f["total"]
        tot_g_ins += f["executed_instrs"]
        cls = badge_class(f["percent"])
        guest_rows_html.append(
            f'<tr><td><a href="{href}">{html.escape(f["path"])}</a></td>'
            f'<td>{html.escape(f["language"])}</td>'
            f'<td class="num {cls}">{f["percent"]:.2f}%</td>'
            f'<td class="num">{f["covered"]}/{f["total"]}</td>'
            f'<td class="num">{f["executed_instrs"]:,}</td></tr>'
        )
    tot_g_pct = (tot_g_cov * 100.0 / tot_g_all) if tot_g_all else 100.0

    # Build Rust rows (excluding `guest_cov` collector itself? Keep it or mark clearly —
    # keeping only the 5 language crates matches `cargo llvm-cov --ignore-filename-regex`!)
    rust_rows = []
    for entry in rust_data["files"]:
        abs_path = entry["filename"]
        rel = os.path.relpath(abs_path, ROOT)
        lines = entry["summary"]["lines"]
        regions = entry["summary"]["regions"]
        # llvm-cov places per-file HTML under `coverage/rust/coverage/<abs_path>.html`
        html_rel = f"rust/coverage{abs_path}.html"
        rust_rows.append(
            (
                rel,
                lines["percent"],
                f"{lines['covered']}/{lines['count']}",
                regions["percent"],
                f"{regions['covered']}/{regions['count']}",
                html_rel,
            )
        )
    rust_rows.sort(key=lambda r: r[0])

    rust_rows_html = []
    for rel, lpct, lfrac, rpct, rfrac, html_rel in rust_rows:
        lcls = badge_class(lpct)
        rcls = badge_class(rpct)
        rust_rows_html.append(
            f'<tr><td><a href="{html.escape(html_rel)}">{html.escape(rel)}</a></td>'
            f'<td class="num {lcls}">{lpct:.2f}%</td>'
            f'<td class="num">{lfrac}</td>'
            f'<td class="num {rcls}">{rpct:.2f}%</td>'
            f'<td class="num">{rfrac}</td></tr>'
        )

    tot_l = rust_data["totals"]["lines"]
    tot_r = rust_data["totals"]["regions"]
    now_str = datetime.now().strftime("%Y-%m-%d %H:%M:%S")

    index_html = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>tiny-languages — Guest &amp; Rust Coverage Report</title>
<style>{CSS}</style>
</head>
<body>
<div class="topbar">
  <h1>tiny-languages Coverage Report</h1>
  <nav class="nav-links">
    <a href="#guest-coverage">Guest Program Coverage ({tot_g_pct:.1f}%)</a>
    <a href="#rust-coverage">Rust Implementation Coverage ({tot_l["percent"]:.1f}%)</a>
    <a href="rust/index.html">Raw llvm-cov Report &rarr;</a>
  </nav>
</div>

<section id="guest-coverage">
  <h2>Guest Program Source Coverage</h2>
  <p class="meta">Generated {now_str} &middot; Traced natively on <code>execution_tape</code> via <code>TraceMask::INSTR</code> + <code>SourceMap</code> across all five languages. Click any guest source file for line-by-line hit counts.</p>
  <table>
    <thead>
      <tr>
        <th>Guest Source File</th>
        <th>Language</th>
        <th class="num">% Lines</th>
        <th class="num">Covered / Total</th>
        <th class="num">VM Instructions</th>
      </tr>
    </thead>
    <tbody>
      {"".join(guest_rows_html)}
      <tr class="total">
        <td>All guest files</td>
        <td>{len(guest_files)} programs</td>
        <td class="num {badge_class(tot_g_pct)}">{tot_g_pct:.2f}%</td>
        <td class="num">{tot_g_cov}/{tot_g_all}</td>
        <td class="num">{tot_g_ins:,}</td>
      </tr>
    </tbody>
  </table>
</section>

<section id="rust-coverage">
  <h2>Rust Implementation Coverage</h2>
  <p class="meta">Measured with <code>cargo llvm-cov --workspace</code>. Click any file to open its annotated llvm-cov source view, or jump to the <a href="rust/index.html">full llvm-cov index</a>.</p>
  <table>
    <thead>
      <tr>
        <th>Rust File</th>
        <th class="num">% Lines</th>
        <th class="num">Covered / Total</th>
        <th class="num">% Regions</th>
        <th class="num">Covered / Total</th>
      </tr>
    </thead>
    <tbody>
      {"".join(rust_rows_html)}
      <tr class="total">
        <td>All Rust files</td>
        <td class="num {badge_class(tot_l["percent"])}">{tot_l["percent"]:.2f}%</td>
        <td class="num">{tot_l["covered"]}/{tot_l["count"]}</td>
        <td class="num {badge_class(tot_r["percent"])}">{tot_r["percent"]:.2f}%</td>
        <td class="num">{tot_r["covered"]}/{tot_r["count"]}</td>
      </tr>
    </tbody>
  </table>
</section>
</body>
</html>
"""
    (SITE_DIR / "index.html").write_text(index_html)

    print_guest_table(guest_files)
    print_rust_table(rust_rows, tot_l, tot_r)
    print(f"\nUnified HTML report: {SITE_DIR / 'index.html'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
