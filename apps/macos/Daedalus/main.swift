import AppKit
import WebKit

final class Desktop: NSObject, NSApplicationDelegate, WKScriptMessageHandlerWithReply, WKNavigationDelegate, NSWindowDelegate {
    #if GOAL_FIXTURE
    private var clockRequests = 0
    private var interactionRequests = 0
    private var formatRequests = 0
    #endif
    private let queue = DispatchQueue(label: "Daedalus.Legion")
    private var bridge: Bridge!
    private var window: NSWindow!
    private var web: WKWebView!
    private let smoke = CommandLine.arguments.contains("--smoke")
    private var fixture: URL?
    private let testRoot = ProcessInfo.processInfo.environment["DAEDALUS_TEST_DIR"]
    private var index: URL!
    private var quitting = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        let home = FileManager.default.homeDirectoryForCurrentUser
        var profile = home.appendingPathComponent("Library/Application Support/Daedalus/desktop")
        if smoke, let testRoot {
            fixture = URL(fileURLWithPath:testRoot)
            profile = fixture!.appendingPathComponent("profile")
        } else if smoke {
            let tmp = URL(fileURLWithPath: "/tmp/dd-" + UUID().uuidString)
            do {
                try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: false,
                                                        attributes: [.posixPermissions: 0o700])
                fixture = tmp
                profile = tmp.appendingPathComponent("profile")
            } catch { fail(error.localizedDescription) }
        }
        NotificationCenter.default.addObserver(forName: PrivateState.recovered, object: nil, queue: nil) { [weak self] note in
            guard let name = note.object as? String else { return }
            DispatchQueue.main.async {
                guard let self else { return }
                if self.smoke { print("OK · recuperado " + name); return }
                let alert = NSAlert()
                alert.messageText = "Se han recuperado los ajustes predeterminados"
                alert.informativeText = "El archivo ilegible se conserva en el perfil local como " + name
                alert.beginSheetModal(for: self.window)
            }
        }
        bridge = Bridge(profile)
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        if smoke, #available(macOS 14.0, *) {
            config.preferences.inactiveSchedulingPolicy = .none
        }
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "desktop")
        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.setValue(false, forKey: "drawsBackground")
        var rect = NSRect(x:0,y:0,width:1160,height:760)
        #if GOAL_FIXTURE
        if smoke && CommandLine.arguments.contains("--compact-test") {
            rect.size = NSSize(width:840,height:550)
        }
        #endif
        window = NSWindow(contentRect:rect,styleMask:[.titled,.closable,.resizable,.miniaturizable,.fullSizeContentView],backing:.buffered,defer:false)
        NSApp.applicationIconImage = NSImage(contentsOf: Bundle.main.url(forResource:"mark",withExtension:"png",subdirectory:"ui")!)
        window.title = "Daedalus"
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width:840,height:550)
        window.delegate = self
        window.appearance = NSAppearance(named:.darkAqua)
        let panel = NSVisualEffectView(frame:rect)
        panel.material = .sidebar
        panel.blendingMode = .behindWindow
        window.contentView = panel
        web.frame = panel.bounds
        web.autoresizingMask = [.width,.height]
        panel.addSubview(web)
        window.center()
        if !smoke { window.setFrameAutosaveName("Daedalus.M3") }
        let menu = NSMenu()
        func group(_ name: String) -> NSMenu {
            let item = NSMenuItem()
            menu.addItem(item)
            let sub = NSMenu(title:name)
            item.submenu = sub
            return sub
        }
        group("Daedalus").addItem(withTitle:"Salir de Daedalus",action:#selector(NSApplication.terminate(_:)),keyEquivalent:"q")
        let file = group("Archivo")
        file.addItem(withTitle:"Abrir carpeta…",action:#selector(openFolder),keyEquivalent:"o").target = self
        file.addItem(withTitle:"Guardar",action:#selector(saveFile),keyEquivalent:"s").target = self
        file.addItem(withTitle:"Cerrar editor o proyecto",action:#selector(closeActive),keyEquivalent:"w").target = self
        let edit = group("Edición")
        for (name,cmd,key) in [("Deshacer","undo:","z"),("Cortar","cut:","x"),("Copiar","copy:","c"),("Pegar","paste:","v"),("Seleccionar todo","selectAll:","a")] {
            edit.addItem(withTitle:name,action:NSSelectorFromString(cmd),keyEquivalent:key)
        }
        NSApp.mainMenu = menu
        index = Bundle.main.url(forResource:"index",withExtension:"html",subdirectory:"ui")!
        web.loadFileURL(index,allowingReadAccessTo:index.deletingLastPathComponent())
        window.makeKeyAndOrderFront(nil)
        if !smoke || CommandLine.arguments.contains("--git-test") {
            NSApp.activate(ignoringOtherApps:true)
        }
    }

    @objc func saveFile() { web.evaluateJavaScript("document.querySelector('section:not([hidden]) .saveFile')?.click()") }
    @objc func closeActive() { web.evaluateJavaScript("window.closeActive()") }

    @objc func openFolder() { web.evaluateJavaScript("document.getElementById('open')?.click()") }
    func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        decisionHandler(action.request.url == index && action.targetFrame?.isMainFrame == true ? .allow : .cancel)
    }
    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        if smoke {
            let url = Bundle.main.url(forResource:"smoke",withExtension:"js")!
            let phase = CommandLine.arguments.contains("--restart") ? "restart" :
                (CommandLine.arguments.contains("--missing") ? "missing" : "first")
            let script = try! String(contentsOf:url,encoding:.utf8)
            let goalTest = CommandLine.arguments.contains("--goal-test")
            let gitTest = CommandLine.arguments.contains("--git-test")
            let dirtyTest = CommandLine.arguments.contains("--dirty-test")
            web.evaluateJavaScript("window.dirtyTest = \(dirtyTest); window.goalTest = \(goalTest); window.gitTest = \(gitTest); window.testPhase = '\(phase)';\n" + script) { _, error in
                if let error { self.fail(error.localizedDescription) }
            }
        }
    }
    private func fail(_ message: String) -> Never {
        fputs(message + "\n",stderr)
        if testRoot == nil, let fixture { try? FileManager.default.removeItem(at: fixture) }
        exit(1)
    }
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler reply: @escaping (Any?, String?) -> Void) {
        guard message.frameInfo.isMainFrame, web.url == index, let input = message.body as? Frame,
              let op = input["op"] as? String else { reply(nil,"Origen no válido"); return }
        var selected: URL?
        if op == "confirmWork" {
            let git = input["git"] as? Bool == true
            if smoke { reply(false,nil); return }
            let alert = NSAlert()
            alert.messageText = git ? "Hay una operación Git en curso" : "Hay trabajo de Legion en curso"
            alert.informativeText = git ? "Espera a que termine antes de cerrar." :
                "Un chat o un objetivo puede seguir consumiendo cuota o quedar interrumpido al salir. Puedes volver y detenerlo antes de cerrar."
            alert.addButton(withTitle:"Volver")
            if !git { alert.addButton(withTitle:"Cerrar de todos modos").hasDestructiveAction = true }
            reply(alert.runModal() == .alertSecondButtonReturn,nil)
            return
        }
        if op == "confirmTerminalEnd" {
            if smoke { reply(!CommandLine.arguments.contains("--failed-terminal"),nil); return }
            let alert = NSAlert()
            let group = input["group"] as? Int
            alert.messageText = group.map { "¿Detener el grupo de procesos \($0)?" } ??
                (input["project"] != nil ? "¿Cerrar la terminal del proyecto?" : "¿Cerrar las terminales abiertas?")
            alert.informativeText = "Se interrumpirá el trabajo en curso. Las sesiones no se restauran al reiniciar."
            alert.addButton(withTitle:"Cancelar")
            alert.addButton(withTitle:group == nil ? "Cerrar" : "Detener").hasDestructiveAction = true
            reply(alert.runModal() == .alertSecondButtonReturn,nil)
            return
        }
        if op == "unsaved", let name = input["name"] as? String {
            let alert = NSAlert()
            alert.messageText = "¿Guardar los cambios antes de continuar?"
            alert.informativeText = name + "\nSi descartas los cambios, perderás las ediciones sin guardar."
            alert.addButton(withTitle:"Guardar")
            alert.addButton(withTitle:"Cancelar").keyEquivalent = "\u{1b}"
            alert.addButton(withTitle:"Descartar").hasDestructiveAction = true
            let answer = smoke ? .alertSecondButtonReturn : alert.runModal()
            reply(answer == .alertFirstButtonReturn ? "save" :
                (answer == .alertThirdButtonReturn ? "discard" : "cancel"), nil)
            return
        }
        if op == "open" {
            if let fixture {
                let name = input["test"] as? String == "B" ? "B" : "A"
                let dir = fixture.appendingPathComponent(name)
                try? FileManager.default.createDirectory(at:dir,withIntermediateDirectories:true)
                let example = "\u{feff}fn main() {\r\n    println!(\"Daedalus\");\n}\r\n"
                try? example.write(to:dir.appendingPathComponent("sample.rs"),atomically:true,encoding:.utf8)
                let large = "A" + String(repeating:"🐐",count:32767) + "FIN"
                try? large.write(to:dir.appendingPathComponent("z-large.txt"),atomically:true,encoding:.utf8)
                try? name.write(to:dir.appendingPathComponent("README.md"),atomically:true,encoding:.utf8)
                if !FileManager.default.fileExists(atPath:dir.appendingPathComponent(".git").path) {
                    let git = Process()
                    git.executableURL = URL(fileURLWithPath:"/usr/bin/git")
                    git.arguments = ["init","-q","-b","main",dir.path]
                    git.environment = ["HOME":fixture.path,"GIT_CONFIG_NOSYSTEM":"1"]
                    do { try git.run(); git.waitUntilExit() } catch { fail(error.localizedDescription) }
                    if git.terminationStatus != 0 { fail("git init") }
                }
                selected = dir
            } else {
                let panel = NSOpenPanel()
                panel.canChooseDirectories = true
                panel.canChooseFiles = false
                panel.prompt = "Abrir proyecto"
                guard panel.runModal() == .OK, let url = panel.url else { reply([:],nil); return }
                selected = url
            }
        } else if op == "drag" {
            if let event = NSApp.currentEvent, event.type == .leftMouseDown { window.performDrag(with:event) }
            reply([:],nil); return
        } else if op == "finish" && smoke {
            if let error = input["error"] as? String { fail(error) }
            reply([:],nil)
            if let ms = input["measurement"] as? Int { print("OK · borrador de B durante commit de A · \(ms) ms") }
            print("OK · Daedalus --smoke")
            NSApp.terminate(nil)
            return
        }
        let folder = selected
        bridge.routeChat(input, reply: reply) {
            self.enqueue(input, op: op, folder: folder, reply: reply)
        }
    }

    private func enqueue(_ input: Frame, op: String, folder: URL?, reply: @escaping (Any?, String?) -> Void) {
        queue.async {
            do {
                if op == "git_change" {
                    let result = try self.bridge.gitChange(input) { root, action, review in
                        DispatchQueue.main.sync {
                            self.confirmGit(root:root, action:action, review:review)
                        }
                    }
                    DispatchQueue.main.async { reply(result,nil) }
                    return
                }
                if op == "desktop" {
                    let target = try self.bridge.desktopTarget(input)
                    DispatchQueue.main.async {
                        target.dispatch(choose:input["choose"] as? Bool == true, smoke:self.smoke, reply:reply)
                    }
                    return
                }
                let result = try folder.map { try self.bridge.select($0) } ?? self.bridge.perform(input, chooseShell: self.chooseShell, review: self.reviewPatch) { prompt in
                    if self.smoke {
                        #if GOAL_FIXTURE
                        if op == "computer", CommandLine.arguments.contains("--goal-test") {
                            if (input["operation"] as? Frame)?["action"] as? String == "profile" { return true }
                            if (input["operation"] as? Frame)?["action"] as? String == "test_clock" {
                                self.interactionRequests += 1
                                return self.interactionRequests == 2
                            }
                            if (input["operation"] as? Frame)?["action"] as? String == "clock_format" {
                                self.formatRequests += 1
                                return self.formatRequests > 1
                            }
                            self.clockRequests += 1
                            return self.clockRequests == 2
                        }
                        if op == "chat", CommandLine.arguments.contains("--git-test"), let fixture = self.fixture,
                           prompt.contains("M395 adjunto"), prompt.contains("sample.rs") {
                            do {
                                try "modificado".write(to:fixture.appendingPathComponent("A/sample.rs"),atomically:true,encoding:.utf8)
                                return true
                            } catch { return false }
                        }
                        if op == "goal", CommandLine.arguments.contains("--goal-test") { return true }
                        if op == "usage", CommandLine.arguments.contains("--goal-test") {
                            return !prompt.contains("Codex") && !prompt.contains("OpenCode")
                        }
                        #endif
                        if op == "chat" && prompt.contains("Borrador de A") && !prompt.contains("Prueba local") {
                            print("OK · modo estricto")
                        }
                        if prompt.contains("Prueba local") && prompt.contains("Borrador de A") && prompt.contains("A externo") {
                            print("OK · vista previa con historial")
                        }
                        return false
                    }
                    return DispatchQueue.main.sync {
                        let alert = NSAlert()
                        if op == "computer" {
                            if (input["operation"] as? Frame)?["action"] as? String == "profile" {
                                alert.messageText = "¿Permitir pruebas automáticas de Reloj?"
                                alert.informativeText = "En este proyecto, /computer podrá abrir y verificar Reloj sin volver a preguntar, incluso después de reiniciar. Solo afecta a esta prueba local.\n\nProyecto · " + prompt
                                alert.addButton(withTitle:"Cancelar").keyEquivalent = "\u{1b}"
                                alert.addButton(withTitle:"Activar automático")
                                return alert.runModal() == .alertSecondButtonReturn
                            }
                            if (input["operation"] as? Frame)?["action"] as? String == "test_clock" {
                                alert.messageText = "¿Probar las dos versiones de Reloj?"
                                alert.informativeText = "Se abrirán en primer plano el original y la corrección. En cada ventana se escribirá 65 en Segundos, se pulsará Convertir y se leerá el resultado. Puedes pausar o detener desde Reloj. Cambiar de ventana interrumpe la prueba. Sin capturas ni modelos.\n\nProyecto · " + prompt
                                alert.addButton(withTitle:"Denegar").keyEquivalent = "\u{1b}"
                                alert.addButton(withTitle:"Probar una vez")
                                return alert.runModal() == .alertSecondButtonReturn
                            }
                            if let operation = input["operation"] as? Frame, operation["action"] as? String == "clock_format" {
                                let keep = (operation["mode"] as? String)?.hasPrefix("keep") == true
                                alert.messageText = keep ? "¿Guardar este formato de hora?" : "¿Autorizar el ajuste de Reloj?"
                                alert.informativeText = prompt
                                alert.addButton(withTitle:"Denegar").keyEquivalent = "\u{1b}"
                                alert.addButton(withTitle:keep ? "Guardar en Reloj" : "Autorizar una vez")
                                return alert.runModal() == .alertSecondButtonReturn
                            }
                            alert.messageText = "¿Abrir Reloj para una prueba local?"
                            alert.informativeText = "Daedalus abrirá su ventana de ensayo una vez, comprobará si aparece en pantalla y la cerrará. Sin capturas, pulsaciones ni envío a modelos.\n\nProyecto · " + prompt
                            alert.addButton(withTitle:"Denegar").keyEquivalent = "\u{1b}"
                            alert.addButton(withTitle:"Permitir una vez")
                            return alert.runModal() == .alertSecondButtonReturn
                        }
                        if op == "goal" || op == "usage" {
                            alert.messageText = op == "usage" ? "Gestión de cuotas" : "Objetivo de Legion"
                            alert.informativeText = String(prompt.prefix(while: { !$0.isNewline }))
                        } else {
                            guard let args = input["operation"] as? Frame, let target = args["target"] as? Frame,
                                  let provider = target["provider"] as? String, let model = target["model"] as? String
                                  else { return false }
                            alert.messageText = "Enviar a " + provider + " · " + model
                            alert.informativeText = "Contenido que enviará Legion. Puede consumir cuota."
                        }
                        let scroll = NSScrollView(frame:NSRect(x:0,y:0,width:480,height:240))
                        scroll.hasVerticalScroller = true
                        let text = NSTextView(frame:scroll.contentView.bounds)
                        text.isEditable = false
                        text.isVerticallyResizable = true
                        text.autoresizingMask = [.width]
                        text.textContainer?.widthTracksTextView = true
                        text.string = prompt
                        scroll.documentView = text
                        alert.accessoryView = scroll
                        alert.addButton(withTitle:"Cancelar")
                        alert.addButton(withTitle:op == "chat" ? "Enviar" : "Confirmar")
                        return alert.runModal() == .alertSecondButtonReturn
                    }
                }
                DispatchQueue.main.async { reply(result,nil) }
            } catch {
                DispatchQueue.main.async { reply(nil,error.localizedDescription) }
            }
        }
    }
    private func reviewPatch(_ patch: PatchReview) -> Bool {
        DispatchQueue.main.sync {
            let dialog = PatchDialog(patch)
            if smoke {
                #if GOAL_FIXTURE
                if CommandLine.arguments.contains("--goal-test") {
                    return dialog.testFixture()
                }
                #endif
                return false
            }
            return dialog.present()
        }
    }

    private func chooseShell(_ path:String) -> String? {
        if smoke { return CommandLine.arguments.contains("--failed-terminal") ? "/invalid-shell" : "/bin/sh" }
        return DispatchQueue.main.sync {
            let alert = NSAlert()
            alert.messageText = "Abrir terminal local"
            alert.informativeText = "Directorio inicial\n" + path + "\n\nLa shell tiene los permisos de tu cuenta y puede acceder a otras carpetas. Solo abre proyectos de confianza."
            let picker = NSPopUpButton(frame:NSRect(x:0,y:0,width:340,height:28))
            let shells = (try? String(contentsOfFile:"/etc/shells", encoding:.utf8)) ?? "/bin/sh"
            picker.addItems(withTitles:shells.components(separatedBy:.newlines).filter {
                $0.hasPrefix("/") && FileManager.default.isExecutableFile(atPath:$0)
            })
            picker.selectItem(withTitle:ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh")
            alert.accessoryView = picker
            alert.addButton(withTitle:"Cancelar")
            alert.addButton(withTitle:"Abrir terminal")
            return alert.runModal() == .alertSecondButtonReturn ? picker.titleOfSelectedItem : nil
        }
    }

    private func confirmGit(root:URL, action:String, review:Frame) -> Bool {
        guard let branch = review["branch"] as? String, let paths = review["paths"] as? [String],
              let change = review["change"] as? Frame else { return false }
        let message = change["message"] as? String
        let target = review["target"] as? String
        let head = review["head"] as? String
        if action == "discard" {
            guard let path = change["path"] as? String, paths == [path],
                  let diff = review["diff"] as? String, !diff.isEmpty else { return false }
        }
        if smoke {
            guard CommandLine.arguments.contains("--git-test"), let fixture,
                  root.path == fixture.resolvingSymlinksInPath().appendingPathComponent("A").path,
                  branch == "main" else { return false }
            if action == "discard" {
                guard let diff = review["diff"] as? String else { return false }
                #if GOAL_FIXTURE
                if paths == ["README.md"], diff.contains("+cambio concurrente") {
                    // Simulate an editor writing between review and confirmation.
                    do {
                        try "versión posterior".write(to:root.appendingPathComponent("README.md"),atomically:true,encoding:.utf8)
                        return true
                    } catch { return false }
                }
                #endif
                if diff.utf8.count > 16384 && diff.contains("+fin del diff") {
                    print("OK · revisión completa de descarte paginada")
                }
                return paths == ["README.md"] && diff.contains("-A externo") && diff.contains("+descartar prueba")
            }
            if action == "publish" { return target == fixture.appendingPathComponent("remote.git").path }
            return paths == ["README.md"] && (action != "commit" || message == "Daedalus smoke")
        }
        let label:String
        var lines = [root.path, "Rama · " + branch]
        switch action {
        case "stage": label = "Preparar"
        case "discard": label = "Descartar cambios"
        case "unstage": label = "Retirar"
        case "commit":
            guard let message else { return false }
            label = "Crear commit"
            lines += ["", "Mensaje", message]
        case "publish":
            guard let target, let head else { return false }
            label = "Publicar"
            lines += ["", "Destino · origin", target, "refs/heads/" + branch, "", "Commit", head]
        default: return false
        }
        if !paths.isEmpty { lines += ["", "Archivos"] + paths }
        if action == "discard", let diff = review["diff"] as? String {
            lines += ["", "Índice (−) y disco (+)", diff]
        }
        let alert = NSAlert()
        alert.messageText = label + " · " + root.lastPathComponent
        alert.informativeText = [
            "stage":"Se preparará el contenido en disco. Los cambios sin guardar quedan fuera.",
            "discard":"Se perderán los cambios sin preparar de este archivo. Se conservarán la versión preparada y los commits. Esta acción no se puede deshacer desde Git.",
            "unstage":"Se conservarán los cambios en disco.",
            "commit":"Solo se incluirán los cambios preparados. El commit será local.",
            "publish":"Se publicará el historial de esta rama hasta el commit indicado, sin forzar."
        ][action] ?? ""
        let scroll = NSScrollView(frame:NSRect(x:0,y:0,width:480,height:220))
        scroll.hasVerticalScroller = true
        let text = NSTextView(frame:scroll.contentView.bounds)
        text.isEditable = false
        text.isVerticallyResizable = true
        text.autoresizingMask = [.width]
        text.textContainer?.widthTracksTextView = true
        text.font = .monospacedSystemFont(ofSize:12, weight:.regular)
        text.string = lines.joined(separator:"\n")
        scroll.documentView = text
        alert.accessoryView = scroll
        alert.addButton(withTitle:"Cancelar")
        let accept = alert.addButton(withTitle:label)
        if action == "discard" { accept.hasDestructiveAction = true }
        return alert.runModal() == .alertSecondButtonReturn
    }

    func windowShouldClose(_ sender:NSWindow) -> Bool { NSApp.terminate(nil); return false }
    func applicationShouldTerminate(_ sender:NSApplication) -> NSApplication.TerminateReply {
        if smoke { return .terminateNow }
        if quitting { return .terminateLater }
        quitting = true
        web.callAsyncJavaScript("return await window.prepareQuit()", arguments:[:], in:nil, in:.page) { result in
            self.quitting = false
            if case .failure(let error) = result {
                let alert = NSAlert()
                alert.messageText = "No se pudo comprobar el trabajo pendiente"
                alert.informativeText = error.localizedDescription
                alert.addButton(withTitle:"Volver")
                alert.addButton(withTitle:"Salir sin guardar")
                sender.reply(toApplicationShouldTerminate:alert.runModal() == .alertSecondButtonReturn)
            } else if case .success(let allowed) = result {
                sender.reply(toApplicationShouldTerminate:allowed as? Bool == true)
            }
        }
        return .terminateLater
    }
    func applicationWillTerminate(_ notification:Notification) {
        if testRoot == nil, let fixture { try? FileManager.default.removeItem(at: fixture) }
    }
}
let app = NSApplication.shared
let desktop = Desktop()
app.setActivationPolicy(.regular)
app.delegate = desktop
app.run()
