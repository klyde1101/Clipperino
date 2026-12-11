import test from "node:test";
import assert from "node:assert/strict";
import {
  extractSupportedUrl,
  platformBadgeLabel,
  platformBrandColor,
} from "./formatters.ts";

test("extractSupportedUrl rejects SSRF, local schemes, and spoofing", () => {
  const blocked = [
    "http://127.0.0.1",
    "http://127.0.0.1:8080/watch?v=1",
    "http://169.254.169.254/latest/meta-data/",
    "http://192.168.1.1/",
    "http://localhost:1420/",
    "file:///etc/passwd",
    "file:///C:/Windows/win.ini",
    "javascript:alert(1)",
    "ftp://www.youtube.com/watch?v=1",
    "https://youtube.com@127.0.0.1/watch?v=1",
    "https://youtube.com.evil.com/watch?v=1",
    "https://notyoutube.com/watch?v=1",
    "https://evilfacebook.com/watch/?v=1",
    "https://instagram.com.attacker.tld/reel/ABC/",
    "https://twitch.tv.attacker.tld/videos/123",
    "https://tiktok.com.evil.com/@user/video/123",
    "https://x.com.evil.com/user/status/123",
    "https://jav.guru.evil.com/12345/sample/",
    "https://pornhub.com.evil.com/view_video.php?viewkey=ph123",
    "https://sulasok.mom.evil.com/sample-video/",
    "https://sulasokvid.icu.evil.com/sample-video/",
  ];

  for (const input of blocked) {
    assert.equal(
      extractSupportedUrl(input),
      null,
      `Expected SSRF/spoof input to be rejected: ${input}`
    );
  }
});

test("extractSupportedUrl rejects command injection strings, unsupported domains, and bare listings/profiles", () => {
  const blocked = [
    "; ls",
    "$(whoami)",
    "`id`",
    "--exec=calc",
    "--config-locations=evil.conf",
    "../../etc/passwd",
    "https://example.com/video.mp4",
    "https://vimeo.com/123456",
    "https://www.youtube.com/", // homepage, not a media item
    "https://www.youtube.com:8443/watch?v=jNQXAC9IVRw", // non-standard port
    "https://user:pass@www.youtube.com/watch?v=jNQXAC9IVRw", // embedded creds
    "https://www.twitch.tv/shroud", // bare live channel, not VOD/clip
    "https://www.tiktok.com/@creator", // bare profile
    "https://www.tiktok.com/@creator/live", // live room
    "https://x.com/home", // feed
    "https://x.com/someuser", // bare profile
    "https://jav.guru/", // homepage
    "https://jav.guru/category/censored/", // listing
    "https://jav.guru/?s=query", // search
    "https://www.pornhub.com/", // homepage
    "https://www.xvideos.com/tags/test", // tag listing
    "https://xhamster.com/categories/test", // category listing
    "https://spankbang.com/s/test/", // search
    "https://www.eporner.com/cat/hd-1080p/", // category listing
    "https://sulasok.mom/", // homepage
    "https://sulasok.mom/category/pinay/", // category listing
    "https://sulasokvid.icu/?s=test", // search
    "",
    "   ",
  ];

  for (const input of blocked) {
    assert.equal(
      extractSupportedUrl(input),
      null,
      `Expected invalid/unsupported input to be rejected: ${input}`
    );
  }
});

test("extractSupportedUrl accepts all 13 supported platforms and exposes brand colors/labels", () => {
  const valid: [string, string, string, string][] = [
    ["https://www.youtube.com/watch?v=jNQXAC9IVRw", "youtube", "YOUTUBE", "#FF0000"],
    ["https://youtu.be/jNQXAC9IVRw", "youtube", "YOUTUBE", "#FF0000"],
    ["https://www.youtube.com/shorts/abcdef12345", "youtube", "YOUTUBE", "#FF0000"],
    ["https://www.twitch.tv/videos/123456789", "twitch", "TWITCH", "#9146FF"],
    ["https://clips.twitch.tv/ClipSlugHere", "twitch", "TWITCH", "#9146FF"],
    ["https://www.facebook.com/watch/?v=123456", "facebook", "FACEBOOK", "#1877F2"],
    ["https://fb.watch/abc123/", "facebook", "FACEBOOK", "#1877F2"],
    ["https://www.instagram.com/reel/ABC123/", "instagram", "INSTAGRAM", "#E1306C"],
    ["https://www.tiktok.com/@user/video/7123456789012345678", "tiktok", "TIKTOK", "#FF0050"],
    ["https://vm.tiktok.com/ZM8abc123/", "tiktok", "TIKTOK", "#FF0050"],
    ["https://x.com/user/status/1234567890123456789", "x", "X", "#1D9BF0"],
    ["https://twitter.com/i/web/status/1234567890123456789", "x", "X", "#1D9BF0"],
    ["https://jav.guru/123456/sample-video-slug/", "javguru", "JAV.GURU", "#E11D48"],
    ["https://www.pornhub.com/view_video.php?viewkey=ph654321", "pornhub", "PORNHUB", "#FF9000"],
    ["https://www.xvideos.com/video.abc123/sample_title", "xvideos", "XVIDEOS", "#DE2600"],
    ["https://xhamster.com/videos/sample-video-123456", "xhamster", "XHAMSTER", "#E34449"],
    ["https://spankbang.com/abcde/video/sample+title", "spankbang", "SPANKBANG", "#FF6B00"],
    ["https://www.eporner.com/video-AbCdEf12345/sample-title/", "eporner", "EPORNER", "#D61F3C"],
    ["https://sulasok.mom/sample-pinay-video/", "sulasok", "SULASOK", "#F43F5E"],
    ["https://sulasokvid.icu/watch.php?id=DtwiJLHism&s=vidara", "sulasok", "SULASOK", "#F43F5E"],
  ];

  for (const [url, platform, expectedLabel, expectedColor] of valid) {
    const res = extractSupportedUrl(url);
    assert.ok(res, `Expected valid URL to match: ${url}`);
    assert.equal(res.platform, platform);
    assert.equal(platformBadgeLabel(platform), expectedLabel);
    assert.equal(platformBrandColor(platform), expectedColor);
  }
});
