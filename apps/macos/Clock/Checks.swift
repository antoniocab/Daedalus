import AppKit

// Compiled only by test-clock.sh. Exercise real controls in a disposable process.
func checkControls() {
    func expect(_ value:String) {
        let actual = controls.advance()
        guard actual == value else {
            fputs("Reloj: expected \(value), got \(actual)\n", stderr)
            exit(1)
        }
    }
    if seconds is NSSecureTextField {
        expect("protected")
        guard seconds.stringValue.isEmpty else { exit(1) }
        emit("OK · campo protegido intacto")
    } else {
        pause.performClick(nil)
        expect("paused")
        guard seconds.stringValue.isEmpty else { exit(1) }
        pause.performClick(nil)
        expect("entered")
        guard seconds.stringValue == "65" else { exit(1) }
        if CommandLine.arguments.contains("--stop") {
            stop.performClick(nil)
            expect("stopped")
            expect("stopped")
            emit("OK · pausa, reanudación y parada irreversible")
        } else {
            let other = NSWindow(contentRect: window.frame, styleMask: [.titled], backing: .buffered, defer: false)
            other.makeKeyAndOrderFront(nil)
            guard !window.isKeyWindow else { exit(1) }
            expect("stopped")
            window.makeKeyAndOrderFront(nil)
            expect("stopped")
            emit("OK · perder y recuperar el foco no reanuda la entrada")
        }
        guard label.stringValue == "—" else { exit(1) }
    }
    exit(0)
}
