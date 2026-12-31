import AppKit

// Two builds share the same controls. Only the seconds padding differs.
#if BROKEN_CLOCK
let version = "Original"
#else
let version = "Corregido"
#endif

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let interaction = CommandLine.arguments.contains("--test-clock")
let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 360, height: 236),
                      styleMask: [.titled], backing: .buffered, defer: false)
window.title = "Reloj · " + version
let label = NSTextField(labelWithString: "—")
final class SecondsField: NSTextField {
    override func setAccessibilityValue(_ value: Any?) {
        guard isEditable, isEnabled, let value = value as? String, Int(value) != nil else { return }
        stringValue = value
    }
}
#if CLOCK_CHECKS
let seconds: NSTextField = CommandLine.arguments.contains("--secure") ? NSSecureTextField() : SecondsField()
#else
let seconds: NSTextField = SecondsField()
#endif
final class ConvertButton: NSButton {
    override func accessibilityPerformPress() -> Bool {
        guard isEnabled else { return false }
        performClick(nil)
        return true
    }
}
let convert = ConvertButton()
let pause = NSButton()
let stop = NSButton()
let status = NSTextField(labelWithString: "Ensayo local · 65 segundos")
let prompt = NSTextField(labelWithString: "Segundos")

func emit(_ value: String) {
    print(value)
    fflush(stdout)
}

final class Controls: NSObject {
    var paused = false
    var stopped = false
    var step = 0

    @objc func calculate() {
        guard let n = Int(seconds.stringValue), n >= 0, n <= 5999 else {
            label.stringValue = "—"
            return
        }
        #if BROKEN_CLOCK
        label.stringValue = String(format: "%02d:%d", n / 60, n % 60)
        #else
        label.stringValue = String(format: "%02d:%02d", n / 60, n % 60)
        #endif
    }

    @objc func toggle() {
        paused.toggle()
        pause.title = paused ? "Reanudar" : "Pausar"
        status.stringValue = paused ? "En pausa" : "Ensayo local · 65 segundos"
    }

    @objc func cancel() {
        stopped = true
        status.stringValue = "Detenido"
    }

    // Cooperative AppKit accessibility adapter. The driver can only advance
    // this fixed sequence. All checks and the action share one main-loop turn.
    func advance() -> String {
        guard !stopped else { return "stopped" }
        guard app.isActive, window.isKeyWindow, window.isVisible,
              window.attachedSheet == nil, seconds.window === window,
              convert.window === window, label.window === window else { return "focus" }
        guard !(seconds is NSSecureTextField), !(seconds.cell is NSSecureTextFieldCell),
              seconds.isEditable, seconds.isEnabled, convert.isEnabled else { return "protected" }
        if paused { return "paused" }
        switch step {
        case 0:
            guard seconds.stringValue.isEmpty else { return "changed" }
            seconds.setAccessibilityValue("65")
            guard seconds.stringValue == "65" else { return "unverified" }
            step += 1
            return "entered"
        case 1:
            guard seconds.stringValue == "65", label.stringValue == "—" else { return "changed" }
            guard convert.accessibilityPerformPress() else { return "unverified" }
            step += 1
            return "pressed"
        case 2:
            guard seconds.stringValue == "65" else { return "changed" }
            step += 1
            guard let value = label.accessibilityValue(), value == "01:5" || value == "01:05" else { return "unverified" }
            return value
        default: return "stopped"
        }
    }
}

let controls = Controls()
func place(_ view: NSView, _ x: Int, _ y: Int, _ width: Int, _ height: Int) {
    view.frame = NSRect(x:x,y:y,width:width,height:height)
    window.contentView?.addSubview(view)
}
func button(_ view:NSButton, _ title:String, _ action:Selector) {
    view.bezelStyle = .rounded
    view.title = title
    view.target = controls
    view.action = action
}
button(convert,"Convertir",#selector(Controls.calculate))
button(pause,"Pausar",#selector(Controls.toggle))
button(stop,"Detener",#selector(Controls.cancel))
seconds.setAccessibilityLabel("Segundos")
label.setAccessibilityLabel("Resultado")
label.font = .monospacedDigitSystemFont(ofSize: 44, weight: .medium)
label.alignment = .center
status.alignment = .center
status.textColor = .secondaryLabelColor
place(prompt,22,191,82,20)
place(seconds,108,190,102,24)
place(convert,218,184,122,34)
place(label,12,107,336,64)
place(status,12,75,336,24)
place(pause,51,21,126,36)
place(stop,183,21,126,36)
window.center()
if interaction {
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps:true)
    window.makeFirstResponder(nil)
    NotificationCenter.default.addObserver(forName:NSWindow.didResignKeyNotification,object:window,queue:.main) { _ in
        controls.cancel()
    }
    #if CLOCK_CHECKS
    DispatchQueue.main.asyncAfter(deadline: .now()+0.6) { checkControls() }
    #else
    FileHandle.standardInput.readabilityHandler = { handle in
        let data = handle.availableData
        DispatchQueue.main.async {
            guard data == Data([1]) else { app.terminate(nil); return }
            emit(controls.advance())
        }
    }
    #endif
} else {
    window.orderFrontRegardless()
}
emit(String(window.windowNumber))
DispatchQueue.main.asyncAfter(deadline: .now() + (interaction ? 18 : 4)) { app.terminate(nil) }
app.run()
