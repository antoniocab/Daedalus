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
    private var interruption: String?
    var stopped: Bool { interruption != nil }
    func lostFocus() {
        guard !stopped else { return }
        interruption = "focus"
        status.stringValue = "Interrumpido por pérdida de foco"
    }
    var step = 0

    var state: ClockProfile.State?
    var automatic = false
    var manualChange = false

    func display(_ value:ClockProfile.State) {
        state = value
        formatToggle.state = value.hours == 24 ? .on : .off
        label.stringValue = value.hours == 24 ? "13:05" : "1:05 PM"
        status.stringValue = value.previous == nil ? "Formato de Reloj" : "Cambio temporal · restauración pendiente"
    }

    @objc func changeFormat() {
        guard !stopped, let plan = formatPlan, let current = state else { return }
        let mode:ClockProfile.Mode = automatic ? plan.mode : (formatToggle.state == .on ? .keep24 : .keep12)
        do {
            let next = try profile.update(current, mode:mode, revision:automatic ? plan.revision : UUID())
            display(next)
        } catch { manualChange = true }
        if !automatic { manualChange = true }
    }

    func advanceFormat(_ plan:ClockProfile.Plan) -> String {
        guard formatToggle.window === window, formatToggle.isEnabled, !manualChange,
              let value = state, (try? profile.read()) == value,
              formatToggle.state == (value.hours == 24 ? .on : .off) else { return "changed" }
        switch step {
        case 0:
            guard value == plan.expected else { return "changed" }
            step += 1
            return "loaded"
        case 1 where plan.mode != .inspect:
            automatic = true
            defer { automatic = false }
            formatToggle.performClick(nil)
            guard !manualChange, state?.revision == plan.revision else { return "changed" }
            step += 1
            return "saved"
        case 1, 2:
            step = 3
            guard label.accessibilityValue() == (value.hours == 24 ? "13:05" : "1:05 PM") else { return "unverified" }
            return String(value.hours)
        default: return "stopped"
        }
    }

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
        guard !stopped else { return }
        interruption = "stopped"
        status.stringValue = "Detenido"
    }

    // Cooperative AppKit accessibility adapter. The driver can only advance
    // this fixed sequence. All checks and the action share one main-loop turn.
    func advance() -> String {
        if let interruption { return interruption }
        guard app.isActive, window.isKeyWindow, window.isVisible,
              window.attachedSheet == nil, seconds.window === window,
              convert.window === window, label.window === window else { return "focus" }
        guard !(seconds is NSSecureTextField), !(seconds.cell is NSSecureTextFieldCell),
              seconds.isEditable, seconds.isEnabled, convert.isEnabled else { return "protected" }
        if paused { return "paused" }
        if let plan = formatPlan { return advanceFormat(plan) }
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
let formatToggle = NSButton(checkboxWithTitle:"Usar formato de 24 horas",target:controls,action:#selector(Controls.changeFormat))
let profile = ClockProfile(directory:URL(fileURLWithPath:FileManager.default.currentDirectoryPath))
let formatPlan:ClockProfile.Plan? = {
    #if CLOCK_CHECKS
    if CommandLine.arguments.contains("--format-stop") || CommandLine.arguments.contains("--format-manual") {
        return ClockProfile.Plan(expected:ClockProfile.State(), mode:.temporary)
    }
    if CommandLine.arguments.contains("--format-restore") {
        guard let state = try? profile.read(), state.previous == 12 else { exit(1) }
        return ClockProfile.Plan(expected:state,mode:.restore)
    }
    #endif
    guard let raw = ProcessInfo.processInfo.environment["CLOCK_PLAN"] else { return nil }
    guard let data = Data(base64Encoded:raw),
          let plan = try? JSONDecoder().decode(ClockProfile.Plan.self, from:data) else { exit(1) }
    return plan
}()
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
if formatPlan != nil {
    guard let current = try? profile.read() else { exit(1) }
    window.title = "Reloj · Preferencias de ensayo"
    prompt.isHidden = true
    seconds.isHidden = true
    convert.isHidden = true
    place(formatToggle,68,185,260,32)
    controls.display(current)
}
window.center()
if interaction {
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps:true)
    window.makeFirstResponder(nil)
    NotificationCenter.default.addObserver(forName:NSWindow.didResignKeyNotification,object:window,queue:.main) { _ in
        controls.lostFocus()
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
