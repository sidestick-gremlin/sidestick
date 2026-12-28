"""Builds the user guide's site (DESIGN.md "The missing helpers' planning pass", "How it's made").

    python tools/guide/build.py            # the site in target/guide/site, opened from files (the zip's guide\\)
    python tools/guide/build.py --public   # the showcase site's copy in target/guide-public/site:
                                           # no testers page, no tester-build note, the recipes on GitHub (until their rewrite)

Zensical builds only inside its project folder, so the sources are gathered first into target/guide: the guide's
pages (docs/guide) and the recipes (docs/RECIPES.md, as recipes.md, its links to repo files kept as their text).
Needs Python 3.11+ and tools/guide/requirements.txt."""

import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "tools" / "guide"
OUT = ROOT / "target" / "guide"
SKIP = {"OUTLINE.md", "preview.html"}
# The public copy leaves this out; a link to it keeps its text.
PRIVATE = {"testers.md"}
# The recipes aren't in the public copy either: a link to them goes to the repo's own page.
RECIPES_ONLINE = "https://github.com/sidestick-gremlin/sidestick/blob/main/docs/RECIPES.md"
# Not shown yet, in either copy: the page stays in docs/guide, the site leaves it out and the doctor page's mention of it.
# Empty today: the mechanism is kept for the next page held back.
NOT_YET: set[str] = set()


def main() -> int:
    global OUT
    public = "--public" in sys.argv[1:]
    if public:
        OUT = ROOT / "target" / "guide-public"
    if OUT.exists():
        shutil.rmtree(OUT)
    docs = OUT / "docs"
    skip = SKIP | NOT_YET | ({"testers.md"} if public else set())
    shutil.copytree(ROOT / "docs" / "guide", docs, ignore=lambda _d, names: [n for n in names if n in skip])
    for page in docs.glob("*.md"):
        text = page.read_text(encoding="utf-8")
        text = text.replace("../RECIPES.md", "recipes.md")
        # The doctor page's list of lines: the add-ons' one left out with its page.
        text = re.sub(r", Add-ons \(when\s+your profile uses one: see \[Add-ons\]\(addons\.md\)\)", "", text)
        page.write_text(text, encoding="utf-8")
        if any(n in text for n in NOT_YET):
            print(f"{page.name} still points at a page not shown yet ({NOT_YET})", file=sys.stderr)
            return 1
    yml = (HERE / "mkdocs.yml").read_text(encoding="utf-8")
    if public:
        private = "|".join(re.escape(n) for n in PRIVATE)
        for page in docs.glob("*.md"):
            text = page.read_text(encoding="utf-8")
            # The test version's note on the home page, then every link to a page left out, as its text.
            text = re.sub(r'!!! note "A test version"\n(?:    .*\n)+\n', "", text)
            text = re.sub(rf"\[([^\]]+)\]\((?:\.\./)?(?:{private})[^)]*\)", r"\1", text)
            text = text.replace("](recipes.md", f"]({RECIPES_ONLINE}")
            page.write_text(text, encoding="utf-8")
        yml = re.sub(r"\n\s*- (?:For testers: testers|Recipes: recipes)\.md", "", yml)
    yml = re.sub(r"\n\s*- Add-ons: addons\.md", "", yml)
    (OUT / "mkdocs.yml").write_text(yml, encoding="utf-8")
    recipes = (ROOT / "docs" / "RECIPES.md").read_text(encoding="utf-8")
    # Links to repo files (examples/profile.toml, COMMANDS.md): the site has no repo, kept as their text.
    recipes = re.sub(r"\[([^\]]+)\]\((?!https?:|#)[^)]*\.(?:toml|md)\)", r"\1", recipes)
    if not public:
        (docs / "recipes.md").write_text(recipes, encoding="utf-8")
    (docs / "stylesheets").mkdir()
    shutil.copy(HERE / "extra.css", docs / "stylesheets" / "extra.css")
    done = subprocess.call([sys.executable, "-m", "zensical", "build", "--clean", "-f", str(OUT / "mkdocs.yml")])
    if done != 0:
        return done
    return local_only(OUT / "site")


def local_only(site: Path) -> int:
    """The offline build still loads the search's helper from unpkg.com: it ships in the site instead (vendor/,
    iframe-worker 1.0.4, MIT). Then nothing may load from the web: the guide opens offline, and nothing leaves the PC."""
    js = site / "assets" / "javascripts"
    shutil.copy(HERE / "vendor" / "iframe-worker-shim.js", js / "iframe-worker-shim.js")
    shutil.copy(HERE / "vendor" / "iframe-worker-LICENSE", js / "iframe-worker-LICENSE")
    # focus-visible, in the theme's scripts: W3C licence, named in its LICENSE without the text.
    shutil.copy(HERE / "vendor" / "focus-visible-LICENSE", js / "focus-visible-LICENSE")
    remote = re.compile(r'<(?:script|link)[^>]*(?:src|href)="https?://[^"]*"')
    bad = []
    for page in site.rglob("*.html"):
        text = page.read_text(encoding="utf-8")
        prefix = "../" * (len(page.relative_to(site).parts) - 1)
        text = text.replace('src="https://unpkg.com/iframe-worker/shim"',
                            f'src="./{prefix}assets/javascripts/iframe-worker-shim.js"')
        page.write_text(text, encoding="utf-8")
        bad += [f"{page.relative_to(site)}: {m}" for m in remote.findall(text)]
    if bad:
        print("Loads from the web (the guide must open offline):", *bad, sep="\n  ")
        return 1
    print("Offline: nothing loads from the web.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
