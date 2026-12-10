import { describe, expect, it } from "vitest";
import {
  adaptDrivembyItem, adaptPersonDto, adaptRexMediaItem,
  adaptSubscriptionDto, deriveTextSpecBadges, resolveBoardSource, sanitizeRexExternalImage,
} from "@/components/board/adapters";
import { resolveRexImageUrl } from "@/lib/rexImg";
import type { MediaStreamDto, TicksStr } from "@/types/phase1";
import { movie, subscription } from "./fixtures";

it("proxies HTTPS image URLs and blocks plaintext external images at render time", () => {
  const external = "https://images.example.com/poster.jpg";
  expect(resolveRexImageUrl(external)).toBe(
    `http://rex-img.localhost/ext?url=${encodeURIComponent(external)}`,
  );
  expect(resolveRexImageUrl("http://images.example.com/poster.jpg")).toBeNull();
  expect(resolveRexImageUrl("h\tttp://images.example.com/poster.jpg")).toBeNull();
  expect(resolveRexImageUrl("//images.example.com/poster.jpg")).toBeNull();
  expect(resolveRexImageUrl("https://user@images.example.com/poster.jpg")).toBeNull();
  expect(resolveRexImageUrl("rex-img://localhost/avatar/abc")).toBe("http://rex-img.localhost/avatar/abc");
  expect(resolveRexImageUrl("http://rex-img.localhost/avatar/abc")).toBe("http://rex-img.localhost/avatar/abc");
});

describe("board item adapters", () => {
  it("keeps the Drivemby seed, maps progress from decimal ticks, and uses controlled artwork", () => {
    const item = movie("The Arrival", {
      itemType: "Episode", seriesName: "Signal", indexNumber: 4, parentIndexNumber: 2,
      runTimeTicks: "200000000" as TicksStr,
      userData: { isFavorite: false, isWatchlisted: false, played: false,
        playbackPositionTicks: "50000000" as TicksStr, playCount: 0 },
    });
    expect(adaptDrivembyItem(item, "en", { rank: 2 })).toMatchObject({
      key: "drivemby:library:film", title: "Signal", rank: 2, mediaKind: "episode",
      posterUrl: item.images.primaryUrl, progress: { percent: 25 },
      source: { kind: "drivemby", catalogId: "library", itemId: "film", item },
    });
  });

  it("uses episode stills for wide cards and prefers backdrops for movies", () => {
    const primaryUrl = "rex-img://localhost/library/film/Primary/0";
    const backdropUrl = "rex-img://localhost/library/series/Backdrop/0";
    const item = movie(undefined, { images: { primaryUrl, backdropUrl } });
    const episode = { ...item, itemType: "Episode" as const };
    expect(adaptDrivembyItem(episode, "en").backdropUrl).toBe(primaryUrl);
    expect(adaptDrivembyItem({ ...episode, images: { backdropUrl } }, "en").backdropUrl).toBe(backdropUrl);
    expect(adaptDrivembyItem(item, "en").backdropUrl).toBe(backdropUrl);
    expect(adaptDrivembyItem({ ...item, images: { primaryUrl } }, "en").backdropUrl).toBe(primaryUrl);
  });

  it("normalizes RexScript artwork and preserves the module reference", () => {
    const item = {
      id: "m1", type: "tmdb" as const, title: "  Signal  ", mediaType: "movie", releaseDate: "2024-02-01",
      posterPath: "/poster.jpg", backdropPaths: ["https://example.com/backdrop.jpg"],
      rating: 8.5,
    };
    expect(adaptRexMediaItem(item, "install", "rex.tmdb")).toMatchObject({
      key: "rexscript:install:m1", title: "Signal", year: 2024, rating: 8.5,
      mediaKind: "movie", source: { kind: "rexscript", installId: "install", widgetId: "rex.tmdb" },
      posterUrl: "rex-img://localhost/ext?url=https%3A%2F%2Fimage.tmdb.org%2Ft%2Fp%2Fw500%2Fposter.jpg",
      backdropUrl: "rex-img://localhost/ext?url=https%3A%2F%2Fexample.com%2Fbackdrop.jpg",
    });
  });

  it("shows elapsed playback time when the Drivemby item is missing a duration", () => {
    const item = movie(undefined, {
      userData: {
        isFavorite: false,
        isWatchlisted: false,
        played: false,
        playbackPositionTicks: "7540000000" as TicksStr,
        playCount: 0,
      },
    });
    expect(adaptDrivembyItem(item, "zh-Hans").progress).toMatchObject({
      remainingText: "看到 12:34",
    });
  });

  it.each(["javascript:example", "file:///example.jpg", "data:image/png;base64,AAAA", "http://example.com/p.jpg", "//example.com/p.jpg"])(
    "blocks %s in all external artwork adapters",
    (url) => {
      expect(sanitizeRexExternalImage(url)).toBeNull();
      expect(adaptRexMediaItem({ id: "m", type: "tmdb", posterPath: url, backdropPath: url }, "i", "w"))
        .toMatchObject({ posterUrl: null, backdropUrl: null });
      expect(adaptPersonDto({ id: "p", name: "Actor", primaryUrl: url }).posterUrl).toBeNull();
      expect(adaptSubscriptionDto({ ...subscription, posterUrl: url }).posterUrl).toBeNull();
    },
  );

  it("preserves person identity and subscription episode context", () => {
    const person = { id: "p", name: "Ada Actor", role: "Pilot",
      primaryUrl: "rex-img://localhost/library/p/Primary/0" };
    expect(adaptPersonDto(person, { catalogId: "library" })).toMatchObject({
      key: "person:library:p", title: person.name, subtitle: "Pilot", posterUrl: person.primaryUrl,
      source: { kind: "person", personId: "p", person },
    });
    expect(adaptSubscriptionDto(subscription)).toMatchObject({
      key: "subscription:subscription", title: subscription.title,
      subtitle: expect.stringMatching(/S2.*E4/), mediaKind: "series",
      source: { kind: "subscription", subscription },
    });
  });

  it.each([["DOVI", "DV"], ["HDR10PLUS", "HDR10+"]] as const)("derives 4K, %s, HEVC and Atmos as text badges", (range, badge) => {
    const stream = { isExternal: false, isTextSubtitleStream: false, isDefault: true } satisfies Partial<MediaStreamDto>;
    const item = movie(undefined, { mediaSources: [{
      id: "source", isSmb: false, container: "mkv",
      mediaStreams: [
        { ...stream, kind: "Video", codec: "hevc", width: 3840, videoRangeType: range },
        { ...stream, kind: "Audio", codec: "truehd", displayTitle: "Dolby Atmos" },
      ],
    }] });
    expect(deriveTextSpecBadges(item)).toEqual(["4K", badge, "HEVC", "Atmos"]);
    expect(deriveTextSpecBadges(movie())).toEqual([]);
  });

  it("projects the Rust canonical Drivemby items source into a renderable query", () => {
    expect(resolveBoardSource({
      kind: "drivemby_items", catalogId: "library", parentId: "folder",
      params: { genres: "Drama, Science Fiction", sortBy: "CommunityRating", sortOrder: "Ascending" },
    })).toEqual({
      kind: "drivemby", catalogId: "library", preset: "items", viewId: "folder",
      genres: ["Drama", "Science Fiction"], sortBy: ["CommunityRating"], sortOrder: "Ascending",
    });
  });
});
