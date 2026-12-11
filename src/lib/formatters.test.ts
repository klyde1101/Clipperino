import test from "node:test";
import assert from "node:assert/strict";
import { extractSupportedUrl, platformBrandColor } from "./formatters.ts";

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
  ];

  for (const input of blocked) {
    assert.equal(
      extractSupportedUrl(input),
      null,
      `Expected SSRF/spoof input to be rejected: ${input}`
    );
  }
});

test("extractSupportedUrl rejects command injection strings and unsupported domains", () => {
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

test("extractSupportedUrl accepts valid YouTube, Twitch, Facebook, and Instagram URLs", () => {
  const valid: [string, string][] = [
    ["https://www.youtube.com/watch?v=jNQXAC9IVRw", "youtube"],
    ["https://youtu.be/jNQXAC9IVRw", "youtube"],
    ["https://www.youtube.com/shorts/abcdef12345", "youtube"],
    ["https://www.twitch.tv/videos/123456789", "twitch"],
    ["https://clips.twitch.tv/ClipSlugHere", "twitch"],
    ["https://www.facebook.com/watch/?v=123456", "facebook"],
    ["https://fb.watch/abc123/", "facebook"],
    ["https://www.instagram.com/reel/ABC123/", "instagram"],
  ];

  for (const [url, platform] of valid) {
    const res = extractSupportedUrl(url);
    assert.ok(res, `Expected valid URL to match: ${url}`);
    assert.equal(res.platform, platform);
  }

  assert.equal(platformBrandColor("youtube"), "#FF0000");
  assert.equal(platformBrandColor("twitch"), "#9146FF");
  assert.equal(platformBrandColor("facebook"), "#1877F2");
  assert.equal(platformBrandColor("instagram"), "#E1306C");
});
