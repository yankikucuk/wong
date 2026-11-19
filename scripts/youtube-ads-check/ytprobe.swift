// ytprobe: the release check of wong's "YouTube ads" category (ADR 0051).
//
// Loads one YouTube page in a WKWebView set up like a wong tab for this
// purpose, with the category's rule lists and page script from the
// repository attached or not, and samples the page once a second: is an
// ad playing (the player's `ad-showing` class, the skip button, the ad
// badge), does the video advance, are ad cards visible, does YouTube show
// a warning. Prints one JSON line with the result.
//
// It never touches wong's data:
// - the website data store is non-persistent (nothing written to disk,
//   no cookies kept, never signed in);
// - the rule lists are compiled into a temporary rule list store that is
//   deleted when the run ends;
// - media elements are muted with a script in an isolated content world,
//   so the run is silent.
//
// The script is attached exactly as wong attaches it: at document start,
// main frame only, in the page's content world.
//
// Usage (run.sh builds it and runs the checks):
//   ytprobe --repository DIR --mode baseline|rules|script|full --url URL
//           --label LABEL [--seconds 60] [--feed] [--shots DIR]

import AppKit
import Foundation
import WebKit

// MARK: - Arguments

/// The command line, read once.
struct Options {
    var repository = ""
    var mode = "full"
    var url = ""
    var label = ""
    var seconds = 60
    /// Scroll the page every five seconds (search results, home feed).
    var feed = false
    /// Where to write the screenshots; none when not given.
    var shots: String?

    init(arguments: [String]) {
        var remaining = arguments.dropFirst().makeIterator()
        while let flag = remaining.next() {
            switch flag {
            case "--repository": repository = remaining.next() ?? repository
            case "--mode": mode = remaining.next() ?? mode
            case "--url": url = remaining.next() ?? url
            case "--label": label = remaining.next() ?? label
            case "--seconds": seconds = Int(remaining.next() ?? "") ?? seconds
            case "--feed": feed = true
            case "--shots": shots = remaining.next()
            default:
                FileHandle.standardError.write(Data("ytprobe: unknown flag \(flag)\n".utf8))
                exit(2)
            }
        }
        guard ["baseline", "rules", "script", "full"].contains(mode), !url.isEmpty, !repository.isEmpty else {
            FileHandle.standardError.write(Data("ytprobe: needs --repository, --url and a known --mode\n".utf8))
            exit(2)
        }
    }

    var usesRules: Bool { mode == "rules" || mode == "full" }
    var usesScript: Bool { mode == "script" || mode == "full" }
}

/// The category's files in the repository (ADR 0051).
func categoryFile(_ name: String, in repository: String) -> URL {
    URL(fileURLWithPath: repository)
        .appendingPathComponent("src/services/content_blocking/youtube_ads")
        .appendingPathComponent(name)
}

// MARK: - Page probes

/// Runs in an isolated client world: reads the shared DOM only, and mutes
/// every media element so the run stays silent.
let domProbe = """
document.querySelectorAll('video, audio').forEach((media) => { media.muted = true; });
const player = document.getElementById('movie_player') || document.querySelector('.html5-video-player');
const video = document.querySelector('video');
const visible = (element) => !!element && element.getClientRects().length > 0 && getComputedStyle(element).display !== 'none' && getComputedStyle(element).visibility !== 'hidden';
const adCardSelectors = ['ytd-ad-slot-renderer', 'ytd-in-feed-ad-layout-renderer', 'ytd-promoted-sparkles-web-renderer', 'ytd-promoted-video-renderer', 'ytd-display-ad-renderer', 'ytd-companion-slot-renderer', 'ytd-action-companion-ad-renderer', 'ytd-banner-promo-renderer', '#masthead-ad', 'ad-slot-renderer', 'ytm-promoted-sparkles-web-renderer'];
const cards = adCardSelectors.flatMap((selector) => Array.from(document.querySelectorAll(selector)));
const skipButton = document.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button-container');
const adBadge = document.querySelector('.ytp-ad-player-overlay, .ytp-ad-player-overlay-layout, .ytp-ad-badge, .ytp-ad-simple-ad-badge, .ytp-ad-preview-container, .ytp-ad-text');
const warning = document.querySelector('ytd-enforcement-message-view-model, #enforcement-message, ytd-enforcement-message-renderer');
const dialogText = Array.from(document.querySelectorAll('tp-yt-paper-dialog, yt-dialog-view-model, #error-screen, .ytp-error, yt-playability-error-supported-renderers')).filter(visible).map((element) => element.innerText.slice(0, 200)).join(' | ');
return {
  href: location.href,
  title: document.title,
  adShowing: !!player && (player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting')),
  skipButton: visible(skipButton),
  adBadge: visible(adBadge),
  videoTime: video ? video.currentTime : -1,
  videoDuration: video ? video.duration : -1,
  warning: visible(warning) || /ad ?blocker|reklam engel/i.test(dialogText),
  dialogText,
  adCardsPresent: cards.length,
  adCardsVisible: cards.filter(visible).length,
  consent: location.hostname.startsWith('consent.')
};
"""

/// Runs in the page world, read-only: how many ad decisions the player
/// itself holds now. Test tool only; wong never runs this.
let playerProbe = """
const player = document.getElementById('movie_player');
let response = null;
try { response = player && player.getPlayerResponse ? player.getPlayerResponse() : null; } catch (error) {}
const count = (value) => Array.isArray(value) ? value.length : 0;
return response ? { adPlacements: count(response.adPlacements), playerAds: count(response.playerAds), adSlots: count(response.adSlots) } : null;
"""

// MARK: - The probe

@MainActor
final class Probe: NSObject, WKNavigationDelegate {
    let options: Options
    var webView: WKWebView!
    var window: NSWindow!
    var samples: [[String: Any]] = []
    var navigationErrors: [String] = []
    /// The temporary rule list store, deleted at the end of the run.
    let ruleStoreDirectory = FileManager.default.temporaryDirectory
        .appendingPathComponent("ytprobe-rules-\(getpid())")

    init(options: Options) { self.options = options }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        navigationErrors.append(error.localizedDescription)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        navigationErrors.append(error.localizedDescription)
    }

    /// A configuration with a non-persistent data store and, by mode,
    /// the category's two rule lists and its page script.
    func makeConfiguration() async throws -> WKWebViewConfiguration {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        configuration.mediaTypesRequiringUserActionForPlayback = []
        configuration.preferences.isElementFullscreenEnabled = true
        let controller = configuration.userContentController
        if options.usesRules {
            try FileManager.default.createDirectory(at: ruleStoreDirectory, withIntermediateDirectories: true)
            guard let store = WKContentRuleListStore(url: ruleStoreDirectory) else {
                throw ProbeError.noRuleStore
            }
            for (index, name) in ["network-rules.json", "hiding-rules.json"].enumerated() {
                let json = try String(contentsOf: categoryFile(name, in: options.repository), encoding: .utf8)
                guard let list = try await store.compileContentRuleList(forIdentifier: "youtube-\(index)",
                                                                        encodedContentRuleList: json) else {
                    throw ProbeError.notCompiled(name)
                }
                controller.add(list)
            }
        }
        if options.usesScript {
            let source = try String(contentsOf: categoryFile("youtube-ads.js", in: options.repository), encoding: .utf8)
            controller.addUserScript(WKUserScript(source: source, injectionTime: .atDocumentStart,
                                                  forMainFrameOnly: true, in: .page))
        }
        return configuration
    }

    func sample() async -> [String: Any] {
        var result: [String: Any] = [:]
        if let dom = try? await webView.callAsyncJavaScript(domProbe, contentWorld: .defaultClient) as? [String: Any] {
            result = dom
        }
        if let player = try? await webView.callAsyncJavaScript(playerProbe, contentWorld: .page) as? [String: Any] {
            result["player"] = player
        }
        return result
    }

    func snapshot(named name: String) async {
        guard let directory = options.shots,
              let image = try? await webView.takeSnapshot(configuration: nil),
              let tiff = image.tiffRepresentation,
              let png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:]) else { return }
        try? png.write(to: URL(fileURLWithPath: directory).appendingPathComponent("\(options.label)-\(name).png"))
    }

    /// Runs the check; false when it could not (the exit status says so).
    func run() async -> Bool {
        defer { try? FileManager.default.removeItem(at: ruleStoreDirectory) }
        do {
            let configuration = try await makeConfiguration()
            let frame = NSRect(x: 0, y: 0, width: 1100, height: 720)
            webView = WKWebView(frame: frame, configuration: configuration)
            webView.navigationDelegate = self
            // On screen, because YouTube does not start videos in a
            // window that is not visible.
            window = NSWindow(contentRect: NSRect(x: 20, y: 20, width: 1100, height: 720),
                              styleMask: [.titled], backing: .buffered, defer: false)
            window.title = "ytprobe \(options.label)"
            window.contentView = webView
            window.orderFrontRegardless()
            guard let address = URL(string: options.url) else { throw ProbeError.badAddress }
            let started = Date()
            webView.load(URLRequest(url: address))
            var shotAd = false
            for second in 1...options.seconds {
                try await Task.sleep(for: .seconds(1))
                var current = await sample()
                current["t"] = second
                samples.append(current)
                if (current["adShowing"] as? Bool) == true && !shotAd {
                    shotAd = true
                    await snapshot(named: "ad")
                }
                if options.feed && second % 5 == 0 {
                    _ = try? await webView.evaluateJavaScript("window.scrollBy(0, 1400)")
                }
            }
            await snapshot(named: "end")
            print(summary(elapsed: Date().timeIntervalSince(started)))
            return true
        } catch {
            print("{\"label\":\"\(options.label)\",\"error\":\"\(error)\"}")
            return false
        }
    }

    /// The run as one JSON line. "Content played" counts seconds in which
    /// the video advanced while no ad was showing.
    func summary(elapsed: TimeInterval) -> String {
        func adVisible(_ sample: [String: Any]) -> Bool {
            (sample["adShowing"] as? Bool) == true || (sample["skipButton"] as? Bool) == true
                || (sample["adBadge"] as? Bool) == true
        }
        var contentSeconds = 0.0
        var firstContentSecond: Int?
        for (previous, next) in zip(samples, samples.dropFirst()) {
            guard let before = previous["videoTime"] as? Double, let after = next["videoTime"] as? Double,
                  after > before, after - before < 3,
                  (previous["adShowing"] as? Bool) != true, (next["adShowing"] as? Bool) != true else { continue }
            contentSeconds += after - before
            if firstContentSecond == nil { firstContentSecond = next["t"] as? Int }
        }
        let last = samples.last ?? [:]
        let firstPlayer = samples.compactMap { $0["player"] as? [String: Any] }.first
        let lastPlayer = samples.compactMap { $0["player"] as? [String: Any] }.last
        let dialogs = Set(samples.compactMap { $0["dialogText"] as? String }.filter { !$0.isEmpty })
        let result: [String: Any] = [
            "label": options.label,
            "mode": options.mode,
            "url": options.url,
            "date": ISO8601DateFormatter().string(from: Date()),
            "ad_seen": samples.contains(where: adVisible),
            "ad_seconds": samples.filter { ($0["adShowing"] as? Bool) == true }.count,
            "content_seconds_played": (contentSeconds * 10).rounded() / 10,
            "first_content_second": firstContentSecond ?? -1,
            "playback_ok": contentSeconds >= 10,
            "warning_seen": samples.contains { ($0["warning"] as? Bool) == true },
            "dialogs": Array(dialogs).sorted(),
            "consent_seen": samples.contains { ($0["consent"] as? Bool) == true },
            "ad_cards_present_max": samples.compactMap { $0["adCardsPresent"] as? Int }.max() ?? -1,
            "ad_cards_visible_max": samples.compactMap { $0["adCardsVisible"] as? Int }.max() ?? -1,
            "player_ads_first": firstPlayer ?? NSNull(),
            "player_ads_last": lastPlayer ?? NSNull(),
            "navigation_errors": navigationErrors,
            "final_href": last["href"] ?? "",
            "title": last["title"] ?? "",
            "elapsed_s": Int(elapsed),
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: result, options: [.sortedKeys]),
              let line = String(data: data, encoding: .utf8) else { return "{}" }
        return line
    }
}

enum ProbeError: Error {
    case noRuleStore
    case notCompiled(String)
    case badAddress
}

let application = NSApplication.shared
application.setActivationPolicy(.accessory)
let options = Options(arguments: CommandLine.arguments)
Task { @MainActor in
    // Held for the whole run: the web view's navigation delegate is weak.
    let probe = Probe(options: options)
    let completed = await probe.run()
    withExtendedLifetime(probe) { exit(completed ? 0 : 1) }
}
application.run()
