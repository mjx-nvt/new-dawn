// newdawn-pdf <in.html> <out.pdf> — prints New Dawn's minutes page to an A4 PDF (D-099).
//
// WebKit's own printing (NSPrintOperation on a WKWebView in an off-screen window), saved to a file:
// exact A4, vector text, fonts embedded. The page lays out its own sheets (210 × 297 mm, zero
// margins) and sets `window.__ndReady` once its fonts and pictures are in. Only that page opens —
// its CSP (set by New Dawn) lets it load local files only, and nothing is kept (no data store).
// Prints "ok <pages>" on success; a reason on stderr and a non-zero exit otherwise.

import AppKit
import PDFKit
import WebKit

@MainActor final class Printer: NSObject, WKNavigationDelegate {
  let web: WKWebView
  let window: NSWindow
  let input: URL
  let output: URL

  init(input: URL, output: URL) {
    self.input = input
    self.output = output
    let a4 = NSRect(x: 0, y: 0, width: 794, height: 1123)
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    web = WKWebView(frame: a4, configuration: config)
    window = NSWindow(contentRect: a4, styleMask: [.borderless], backing: .buffered, defer: false)
    window.contentView = web
    window.setFrameOrigin(NSPoint(x: -10000, y: -10000))
    super.init()
    web.navigationDelegate = self
    // Fonts live in the app's resources and the library's brand folders: read access to files only.
    web.loadFileURL(input, allowingReadAccessTo: URL(fileURLWithPath: "/"))
  }

  func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
    // The page itself, nothing else: its fonts and pictures are loads, not navigations.
    decisionHandler(action.request.url?.standardizedFileURL == input.standardizedFileURL ? .allow : .cancel)
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    Task { await self.whenReady() }
  }

  func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
    fail("couldn't open the page: \(error.localizedDescription)")
  }

  func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
    fail("couldn't open the page: \(error.localizedDescription)")
  }

  func whenReady() async {
    for _ in 0..<200 {
      if (try? await web.evaluateJavaScript("window.__ndReady === true")) as? Bool == true { break }
      try? await Task.sleep(nanoseconds: 50_000_000)
    }
    let info = NSPrintInfo()
    info.paperSize = NSSize(width: 595.2756, height: 841.8898)
    info.topMargin = 0
    info.bottomMargin = 0
    info.leftMargin = 0
    info.rightMargin = 0
    info.horizontalPagination = .fit
    info.verticalPagination = .automatic
    info.jobDisposition = .save
    info.dictionary()[NSPrintInfo.AttributeKey.jobSavingURL] = output
    let operation = web.printOperation(with: info)
    operation.showsPrintPanel = false
    operation.showsProgressPanel = false
    operation.view?.frame = web.bounds
    operation.runModal(for: window, delegate: self, didRun: #selector(done(_:success:context:)), contextInfo: nil)
  }

  @objc func done(_ operation: NSPrintOperation, success: Bool, context: UnsafeMutableRawPointer?) {
    guard success, let pdf = PDFDocument(url: output) else { fail("printing failed") }
    print("ok \(pdf.pageCount)")
    exit(0)
  }

  func fail(_ why: String) -> Never {
    FileHandle.standardError.write(Data((why + "\n").utf8))
    exit(1)
  }
}

let args = CommandLine.arguments
guard args.count == 3 else {
  FileHandle.standardError.write(Data("usage: newdawn-pdf <in.html> <out.pdf>\n".utf8))
  exit(64)
}
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
var printer: Printer?
DispatchQueue.main.async {
  MainActor.assumeIsolated {
    printer = Printer(input: URL(fileURLWithPath: args[1]), output: URL(fileURLWithPath: args[2]))
  }
}
DispatchQueue.main.asyncAfter(deadline: .now() + 60) {
  FileHandle.standardError.write(Data("timed out\n".utf8))
  exit(2)
}
app.run()
