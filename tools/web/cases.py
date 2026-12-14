from dataclasses import dataclass

@dataclass(frozen=True)
class Visit:
    name: str
    address: str
    scripts: bool = False
    external: bool = False
    activity: str = ""

CASES = (
    Visit("facebook", "www.facebook.com", True, True),
    Visit("wikipedia", "www.wikipedia.org"),
    Visit("wikipedia-article", "en.wikipedia.org/wiki/Rust"),
    Visit("elitepvpers", "www.elitepvpers.com"),
    Visit("keywords", "rust language"),
    Visit("example", "example.org"),
    Visit("iana", "www.iana.org"),
    Visit("iana-domains", "www.iana.org/domains/reserved"),
    Visit("mdn-js", "developer.mozilla.org/en-US/docs/Web/JavaScript"),
    Visit(
        "mdn-list",
        "mdn.github.io/learning-area/javascript/apis/document-manipulation/shopping-list-finished.html",
        True,
        activity="list",
    ),
    Visit(
        "mdn-guess",
        "mdn.github.io/learning-area/javascript/introduction-to-js-1/first-splash/number-guessing-game.html",
        True,
        activity="guess",
    ),
    Visit("mdn-css", "mdn.github.io/learning-area/css/css-layout/flexbox/flexbox0.html"),
    Visit("w3c", "www.w3.org"),
    Visit("css", "www.w3.org/Style/CSS/"),
    Visit("rust", "rust-lang.org"),
    Visit("rust-book", "doc.rust-lang.org/book/"),
    Visit("python", "www.python.org"),
    Visit("python-docs", "docs.python.org/3/"),
    Visit("linux", "www.kernel.org"),
    Visit("freebsd", "www.freebsd.org"),
    Visit("qemu", "www.qemu.org"),
    Visit("mozilla", "www.mozilla.org"),
    Visit("github", "github.com"),
    Visit("hacker-news", "news.ycombinator.com"),
    Visit("duckduckgo", "duckduckgo.com", True),
    Visit("google", "www.google.com"),
    Visit("stackoverflow", "stackoverflow.com"),
    Visit("react", "react.dev", True),
    Visit("vue", "vuejs.org", True),
    Visit("svelte", "svelte.dev", True),
    Visit("webdev", "web.dev"),
    Visit("project-gutenberg", "www.gutenberg.org"),
    Visit("mit", "www.mit.edu"),
    Visit("wiktionary", "www.wiktionary.org"),
    Visit("debian", "www.debian.org"),
    Visit("http", "www.rfc-editor.org/rfc/rfc9110.html"),
)
