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
    if let plan = formatPlan {
        expect("loaded")
        expect("saved")
        do {
            let saved = try profile.read()
            guard saved.revision == plan.revision else { exit(1) }
            if CommandLine.arguments.contains("--format-stop") {
                stop.performClick(nil)
                expect("stopped")
                guard saved.hours == 24, saved.previous == 12, try profile.read() == saved else { exit(1) }
                emit("OK · parada después de guardar, restauración pendiente")
            } else if plan.mode == .restore {
                expect("12")
                guard saved.previous == nil else { exit(1) }
                emit("OK · recuperación explícita en un proceso nuevo")
            } else {
                // A manual change away and back to 24 h must supersede our revision.
                formatToggle.performClick(nil)
                formatToggle.performClick(nil)
                expect("changed")
                do {
                    _ = try profile.update(saved,mode:.restore,revision:UUID())
                    exit(1)
                } catch ClockProfile.Issue.changed {}
                let final = try profile.read()
                guard final.hours == 24, final.previous == nil, final.revision != saved.revision else { exit(1) }
                emit("OK · restauración obsoleta bloqueada tras cambio manual")
            }
        } catch { fputs("Clock profile check failed: \(error)\n",stderr); exit(1) }
        exit(0)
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
        if CommandLine.arguments.contains("--unreadable") {
            expect("pressed")
            label.stringValue = "Resultado no disponible"
            expect("unverified")
            expect("stopped")
            emit("OK · resultado ilegible sin verificación ni repetición")
            exit(0)
        } else if CommandLine.arguments.contains("--changed") {
            seconds.stringValue = "80"
            expect("changed")
            guard seconds.stringValue == "80" else { exit(1) }
            emit("OK · edición manual respetada antes de Convertir")
        } else if CommandLine.arguments.contains("--stop") {
            pause.performClick(nil)
            expect("paused")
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
