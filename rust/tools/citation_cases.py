"""Reference answers for the citation port. Run with the venv's python -I from the repo root."""
import itertools
import json
import sys
from datetime import date

sys.path.insert(0, "src")
sys.stdout.reconfigure(encoding="utf-8")
from babysitter.citations import (Source, as_record, every_style, missing_note, mla, parse_date, restyle_command, rich,
                                  site_from_host, source_from_html, source_from_title)

ACC = date(2026, 12, 5)
author_sets = [
    (), ("Jane Smith",), ("Smith, Jane",), ("Jane Smith", "Bob Jones"), ("Ludwig van Beethoven", "Martin Luther King Jr."),
    ("Ann Lee", "Bo Chu", "Cy Dee"), tuple(f"Person{i} Name{i}" for i in range(8)), tuple(f"A{i} B{i}" for i in range(12)),
    ("World Health Organization",), ("Mary-Kate O'Neil",), ("J. R. R. Tolkien",), tuple(f"X{i} Y{i}" for i in range(22)),
]
dates = [None, (2023,), (2023, 5), (2023, 5, 4)]
kinds = [
    dict(title="Climate change: a review | The Guardian", site="The Guardian", url="https://www.theguardian.com/climate/2023/review"),
    dict(title="Photosynthesis", site="Wikipedia", url="https://en.wikipedia.org/wiki/Photosynthesis"),
    dict(title="", site="", url="https://example.com/page/"),
    dict(title="How to Bake Bread?", site="Serious Eats", publisher="Dotdash Meredith", url="https://www.seriouseats.com/bread"),
    dict(title="Deep learning for proteins", journal="Nature", site="Nature", volume="12", issue="3", pages="45–67",
         doi="10.1038/s41586-021-03819-2", url="https://www.nature.com/articles/x"),
    dict(title="A study", journal="Science", site="Science", volume="7", url="https://science.org/a"),
    dict(title="Report: The State of Things - BBC News", site="BBC News", url="https://www.bbc.co.uk/news/123"),
]
sources = []
for (ai, authors), published, kind in itertools.product(enumerate(author_sets), dates, kinds):
    if ai > 6 and published not in (None, (2023, 5, 4)):
        continue
    full = (published + (None, None))[:3] if published else None
    sources.append(Source(authors=authors, published=full, accessed=ACC, **kind))

pages = [
    ("https://www.nytimes.com/2023/05/04/science/bees.html", """<html><head><title>Bees Are Back - The New York Times</title>
<meta property="og:site_name" content="The New York Times"><meta name="byl" content="By Jane Doe and John Roe">
<meta property="article:published_time" content="2023-05-04T10:00:00Z"><meta property="og:title" content="Bees Are Back &amp; Buzzing">
</head><body></body></html>"""),
    ("https://en.wikipedia.org/wiki/Bee", """<html><head><title>Bee - Wikipedia</title>
<script type="application/ld+json">{"@context":"https://schema.org","@type":"Article","name":"Bee","publisher":{"@type":"Organization","name":"Wikimedia Foundation, Inc."},"datePublished":"2001-09-17T00:00:00Z","dateModified":"2023-11-02T08:00:00Z"}</script>
</head></html>"""),
    ("https://journals.example.org/a/1", """<head><meta name="citation_title" content="Gut microbes and mood">
<meta name="citation_author" content="Smith, Anna"><meta name="citation_author" content="Lee, Bo">
<meta name="citation_journal_title" content="Journal of Things"><meta name="citation_volume" content="4">
<meta name="citation_issue" content="2"><meta name="citation_firstpage" content="10"><meta name="citation_lastpage" content="20">
<meta name="citation_doi" content="doi:10.1234/abcd.5678"><meta name="citation_publication_date" content="2021/03/15"></head>"""),
    ("https://blog.example.com/post", """<html><head><title>My Post :: Example Blog</title>
<meta name="author" content="admin"><meta name="date" content="March 3rd, 2022">
<script type="application/ld+json">[{"@type":["BlogPosting"],"headline":"My Post Headline","author":[{"name":"Sam Q"},{"name":"https://x.com/sam"}]}]</script>
</head></html>"""),
    ("https://www.example.co.uk/x", "<html><head><TITLE>Plain page</TITLE><meta name='description' content='x'></head></html>"),
    ("https://news.site.com/a", """<head><title>Story | Site News</title><meta property="og:site_name" content="Site News">
<meta name="author" content="Site News"><meta property="article:modified_time" content="2020-01-02"></head>"""),
    ("https://example.org/graph", """<script type="application/ld+json">{"@graph":[{"@type":"WebSite","name":"Ex"},{"@type":"NewsArticle","headline":"Graph &amp; Story","author":{"@type":"Person","name":"Written by Kim Park"},"datePublished":"2019-07"}]}</script>"""),
]
phrases = ["now in apa", "give me that in chicago", "is mla better than apa", "in all styles", "harvard please", "now in ieee format",
           "and in bibtex too", "2023-05-04T10:00Z", "May 4, 2023", "4 May 2023", "2023", "Sept. 12th 1999", "12/05/2023", "hello",
           "3rd of march, 2021", "chicago footnote", "chicago author date", "switch to vancouver"]
hosts = [("https://www.nytimes.com/x", "Bees - The New York Times - Nytimes"), ("https://en.wikipedia.org/wiki/X", "X - Wikipedia"),
         ("https://bbc.co.uk/news", "News | BBC"), ("https://localhost:8080/p", "Page"), ("https://m.example.com.au/p", "A — Example")]


def record(s):
    r = as_record(s)
    return r


print(json.dumps({
    "sources": [{"source": record(s), "all": every_style(s) + "\n\n" + missing_note(s) + "\n" + rich(mla(s))} for s in sources],
    "pages": [{"url": u, "html": h, "source": record(source_from_html(h, u, ACC))} for u, h in pages],
    "phrases": [[p, restyle_command(p), list(parse_date(p)) if parse_date(p) else None] for p in phrases],
    "hosts": [[u, t, f"{site_from_host(u)}|{source_from_title(t, u, ACC).title}"] for u, t in hosts],
}, ensure_ascii=False))
