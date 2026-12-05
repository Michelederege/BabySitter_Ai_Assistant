"""Reference answers for the social search port. Run with the venv's python -I from the repo root."""
import json
import sys

sys.path.insert(0, "src")
sys.stdout.reconfigure(encoding="utf-8")
from babysitter.plugins.tools.social import SocialSearchError, _find_credit, prepare, summarize

prep = [("tiktok-posts", "pasta recipe"), ("tiktok-hashtag", "#fyp"), ("tiktok-hashtag", "two words"), ("tiktok-profile", "@someone"),
        ("tiktok-profile", "a/b"), ("youtube-transcript", "https://www.youtube.com/watch?v=abc&t=1"), ("youtube-transcript", "ftp://x"),
        ("reddit-comments", "https://user:pw@reddit.com/r/x"), ("credits", "ignored"), ("reddit", ""), ("reddit", "x" * 301),
        ("nope", "x"), ("instagram-reels", "café & crème?"), ("youtube", "  spaced  out  ")]
out = []
for a, t in prep:
    try:
        out.append([a, t, prepare(a, t).url])
    except (SocialSearchError, ValueError) as e:
        out.append([a, t, f"ERR {e}"])
payloads = [
    {"search_item_list": [{"aweme_info": {"desc": "Best  pasta\nrecipe", "share_url": "https://tiktok.com/v/1", "author": {"unique_id": "chef"}}},
                          {"aweme_info": {"desc": "Best  pasta\nrecipe", "share_url": "https://tiktok.com/v/1", "author": {"unique_id": "chef"}}},
                          {"aweme_info": {"desc": "x" * 300, "url": "notalink"}}]},
    [{"title": "Video", "link": "https://youtube.com/watch?v=1", "channel": {"handle": "@c", "name": "C"}} for _ in range(3)]
    + [{"title": f"V{i}", "url": f"https://y/{i}", "username": f"u{i}"} for i in range(20)],
    {"user": {"nickname": "Nick", "unique_id": "nick1", "stats": {"followers": 5}}},
    {"data": {"posts": [{"url": "https://reddit.com/r/a", "author": {"name": "bob"}}, {"url": "ftp://no"}]}},
]
credits = [{"credits": 42}, {"credits": 4.5}, {"data": {"balance": "1,000 "}}, {"x": 1}, {"credit": True, "remaining": 3}]
print(json.dumps({"prepare": out, "summaries": [[p, summarize(p)] for p in payloads],
                  "credits": [[c, _find_credit(c, 0)] for c in credits]}, ensure_ascii=False))
