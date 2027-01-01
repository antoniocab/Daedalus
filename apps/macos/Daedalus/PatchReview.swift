import AppKit

// The native bridge retains the receipt. Only the presentation is decoded.
struct PatchReview {
    enum Decision: String { case show, approve, apply }

    struct Receipt: Decodable {
        let task: String
        let result: Result
        struct Result: Decodable {
            let plan, review, evidence, diff: String
            let attempt: Int
        }
    }

    private struct Plan: Decodable {
        let reason: String?
        let tasks: [Task]
        struct Task: Decodable { let task: String; let files: [String]? }
    }

    let receipt: Receipt
    let root: URL
    let goal: Int
    let decision: Decision

    init(detail: String, root: URL, goal: Int, decision: Decision) throws {
        guard let receipt = try? JSONDecoder().decode(Receipt.self, from: Data(detail.utf8)),
              receipt.result.diff.hasPrefix("diff --git "), receipt.result.diff.contains("\n@@ ")
        else { throw Failure("No se pudo leer el parche completo. Revisa la propuesta en Legion CLI.") }
        self.receipt = receipt
        self.root = root
        self.goal = goal
        self.decision = decision
    }

    var plan: String {
        let text = receipt.result.plan
        guard let plan = try? JSONDecoder().decode(Plan.self, from: Data(text.utf8)) else {
            return text
        }
        var parts = [plan.reason].compactMap { $0 }
        for (index, item) in plan.tasks.enumerated() {
            let paths = item.files?.joined(separator: ", ") ?? ""
            parts.append("\(index + 1). \(item.task)" + (paths.isEmpty ? "" : "\n" + paths))
        }
        return parts.joined(separator: "\n\n")
    }
}

struct PatchLines {
    let code = NSMutableAttributedString()
    private(set) var added = 0, removed = 0, files = 0

    init(_ diff: String) {
        let font = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
        let bold = NSFont.monospacedSystemFont(ofSize: 12, weight: .semibold)
        var inHunk = false
        code.beginEditing()
        // Split on LF only, so CRLF in the original file survives copying.
        for (i, slice) in diff.utf8.split(separator: 10, omittingEmptySubsequences: false).enumerated() {
            let line = String(decoding: slice, as: UTF8.self)
            if i > 0 { code.append(NSAttributedString(string: "\n")) }
            var attributes: [NSAttributedString.Key: Any] = [
                .font: font, .foregroundColor: NSColor.labelColor
            ]
            if line.hasPrefix("diff --git ") {
                files += 1
                inHunk = false
                attributes[.font] = bold
                attributes[.foregroundColor] = NSColor.controlAccentColor
            } else if line.hasPrefix("@@") {
                inHunk = true
                attributes[.foregroundColor] = NSColor.systemBlue
                attributes[.backgroundColor] = NSColor.systemBlue.withAlphaComponent(0.10)
            } else if inHunk && (line.hasPrefix("+") || line.hasPrefix("-")) {
                let addition = line.hasPrefix("+")
                if addition { added += 1 } else { removed += 1 }
                let color = addition ? NSColor.systemGreen : NSColor.systemRed
                attributes[.backgroundColor] = color.withAlphaComponent(0.19)
                attributes[.font] = bold
            } else if !inHunk || line.hasPrefix("\\") {
                attributes[.foregroundColor] = NSColor.secondaryLabelColor
            }
            code.append(NSAttributedString(string: line, attributes: attributes))
        }
        code.endEditing()
    }
}

final class PatchDialog {
    private let alert = NSAlert()
    private let tabs = NSTabView()
    private let decision: PatchReview.Decision
    #if GOAL_FIXTURE
    private let original: String
    #endif

    init(_ patch: PatchReview) {
        decision = patch.decision
        let result = patch.receipt.result
        #if GOAL_FIXTURE
        original = result.diff
        #endif
        let changes = PatchLines(result.diff)
        let detail = NSMutableAttributedString()
        for (heading, body) in [("Objetivo", patch.receipt.task), ("Verificación", result.evidence),
                                ("Revisión del coordinador", result.review), ("Plan", patch.plan)]
        where !body.isEmpty {
            detail.append(NSAttributedString(string: heading + "\n", attributes: [
                .font: NSFont.boldSystemFont(ofSize: 13), .foregroundColor: NSColor.labelColor]))
            detail.append(NSAttributedString(string: body + "\n\n", attributes: [
                .font: NSFont.systemFont(ofSize: 13), .foregroundColor: NSColor.labelColor]))
        }
        let visible = NSScreen.main?.visibleFrame.size ?? NSSize(width: 1024, height: 768)
        tabs.frame = NSRect(x: 0, y: 0, width: min(760, visible.width * 0.72),
                            height: min(460, visible.height * 0.51))
        addTab("Cambios   +\(changes.added)   −\(changes.removed)", changes.code)
        addTab("Informe · Intento \(result.attempt)", detail)
        tabs.selectTabViewItem(at: 0)
        alert.accessoryView = tabs
        let files = changes.files == 1 ? "1 archivo" : "\(changes.files) archivos"
        alert.messageText = "Objetivo #\(patch.goal) · \(files)"
        let explanation: String
        switch decision {
        case .show:
            explanation = "Vista previa de la propuesta."
            alert.addButton(withTitle: "Cerrar")
        case .approve:
            explanation = "La aprobación deja el parche pendiente de aplicación."
            alert.addButton(withTitle: "Cancelar")
            alert.addButton(withTitle: "Aprobar parche")
        case .apply:
            explanation = "Aplicar modificará los archivos de este proyecto."
            alert.addButton(withTitle: "Cancelar")
            alert.addButton(withTitle: "Aplicar cambios")
        }
        alert.informativeText = "\(patch.root.path)\n\(explanation)"
    }

    private func addTab(_ title: String, _ content: NSAttributedString) {
        let tab = NSTabViewItem()
        tab.label = title
        let scroll = NSScrollView(frame: tabs.contentRect)
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        let text = NSTextView(frame: scroll.contentView.bounds)
        text.isEditable = false
        text.isSelectable = true
        text.isVerticallyResizable = true
        text.autoresizingMask = [.width]
        text.textContainerInset = NSSize(width: 12, height: 12)
        text.textContainer?.widthTracksTextView = true
        text.textStorage?.setAttributedString(content)
        text.setAccessibilityLabel(title)
        scroll.documentView = text
        tab.view = scroll
        tabs.addTabViewItem(tab)
    }

    func present() -> Bool {
        alert.runModal() == .alertSecondButtonReturn && decision != .show
    }

    #if GOAL_FIXTURE
    func testFixture() -> Bool {
        func content(_ index: Int) -> String {
            tabs.selectTabViewItem(at: index)
            let scroll = tabs.selectedTabViewItem?.view as? NSScrollView
            return (scroll?.documentView as? NSTextView)?.string ?? ""
        }
        alert.layout()
        let code = content(0), report = content(1)
        let malformed = #"{"task":"task","result":{"diff":"invalid","attempt":1,"evidence":"","review":"","plan":""}}"#
        precondition((try? PatchReview(detail: malformed, root: URL(fileURLWithPath: "/"), goal: 1, decision: .approve)) == nil)
        precondition(code.utf8.elementsEqual(original.utf8))
        let sample = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n--- old\r\n+++ new\r\ndiff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1 +1,2 @@\n context\n+🐐\n"
        let lines = PatchLines(sample)
        precondition(lines.files == 2 && lines.added == 2 && lines.removed == 1)
        precondition(lines.code.string.utf8.elementsEqual(sample.utf8))
        precondition(code.contains("diff --git a/src/lib.rs") && code.contains("@@"))
        precondition(code.contains("--- /dev/null") && code.contains("+++ b/tests/extra.rs") && code.contains("+++ b/tests/value.rs"))
        precondition(report.contains("verified") && report.contains("fix") && !report.contains("\"tasks\":"))
        precondition(alert.buttons.count == (decision == .show ? 1 : 2))
        tabs.selectTabViewItem(at: 0)
        let button = alert.buttons.last!
        let timer = Timer(timeInterval: 0.2, repeats: true) { timer in
            guard let window = button.window, window.isVisible,
                  NSApp.modalWindow === window, button.isEnabled else { return }
            timer.invalidate()
            button.performClick(nil)
        }
        RunLoop.main.add(timer, forMode: .modalPanel)
        defer { timer.invalidate() }
        let result = present()
        precondition(result == (decision != .show))
        print("OK · revisión nativa · \(decision.rawValue)")
        fflush(stdout)
        return result
    }
    #endif
}
