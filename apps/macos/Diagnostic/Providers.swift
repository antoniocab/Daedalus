import AppKit
import SwiftUI
import Foundation

struct Installation: Decodable, Identifiable {
    let id: String
    let path: String?
    let version: String?
    let roles: [String]

    var name: String {
        ["claude":"Claude Code", "opencode":"OpenCode", "deepseek":"DeepSeek Harness",
         "codex":"Codex", "antigravity":"Antigravity"][id] ?? id
    }
    var package: String? {
        ["claude":"@anthropic-ai%2Fclaude-code", "opencode":"@opencode%2Fcli",
         "codex":"@openai%2Fcodex", "deepseek":"@deepseek-ai%2Fdsh"][id]
    }
    var origin: String {
        guard let path else { return "Sin localizar" }
        if path.contains("/.vscode/extensions/") { return "Extensión de VS Code" }
        if path.contains("/ChatGPT.app/") { return "ChatGPT para Mac" }
        if path.contains("/OpenCode.app/") { return "OpenCode para Mac" }
        return "PATH local"
    }
    var capabilities: String {
        let labels = ["direct":"Directo", "chat":"Chat", "cycle_coordinator":"Coordinación",
                      "executor":"Ejecución", "reviewer":"Revisión", "tool_coordinator":"Herramientas"]
        return roles.compactMap { labels[$0] }.joined(separator:" · ")
    }

    // Only the bundled helper decides which executables Legion would use.
    static func scan(versions: Bool) throws -> [Installation] {
        let process = Process()
        process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/legion-host")
        process.arguments = ["providers", versions ? "--versions" : "--installed"]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardInput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        try process.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else { throw Failure("No se pudo consultar Legion.") }
        return try JSONDecoder().decode([Installation].self, from: data)
    }

    static func stable(_ value: String) -> [Int]? {
        let pieces = value.split(separator:".", omittingEmptySubsequences:false)
        guard pieces.count == 3, pieces.allSatisfy({ !$0.isEmpty && $0.allSatisfy({ $0.isASCII && $0.isNumber }) }) else { return nil }
        let numbers = pieces.compactMap { Int($0) }
        return numbers.count == 3 ? numbers : nil
    }
    static func status(installed: String, latest: String) -> String {
        guard let remote = stable(latest) else { return "Sin datos" }
        guard let local = stable(installed) else { return "Canal distinto" }
        if local == remote { return "Coincide" }
        return local.lexicographicallyPrecedes(remote) ? "Estable más reciente" : "Versión local superior"
    }
}

private struct Release: Decodable { let version: String }
final class Monitor: ObservableObject {
    @Published var diagnostic = "Conectando con Legion…"
    @Published var rows: [Installation] = []
    @Published var latest: [String:String] = [:]
    @Published var confirm = false
    @Published var busy = false
    @Published var probed = false
    @Published var message = "La detección local no inicia agentes."

    func scan(_ versions: Bool) {
        guard !busy else { return }
        busy = true
        DispatchQueue.global(qos:.userInitiated).async {
            let result = Result { try Installation.scan(versions:versions) }
            DispatchQueue.main.async {
                defer { self.busy = false }
                switch result {
                case .success(let items):
                    self.rows = items
                    self.probed = versions
                    self.latest.removeAll()
                    self.message = versions ? "Versiones leídas con --version · " + Date().formatted(date:.omitted,time:.standard) : "Rutas locales de esta app. Los roles indican soporte del adaptador."
                case .failure(let error):
                    self.rows = []
                    self.probed = false
                    self.message = error.localizedDescription
                }
            }
        }
    }

    @MainActor func compare() async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        let config = URLSessionConfiguration.ephemeral
        config.httpShouldSetCookies = false
        config.urlCredentialStorage = nil
        config.timeoutIntervalForResource = 10
        let session = URLSession(configuration:config)
        defer { session.finishTasksAndInvalidate() }
        latest.removeAll()
        var failed = 0
        for item in rows where item.version != nil {
            guard let package = item.package,
                  let url = URL(string:"https://registry.npmjs.org/\(package)/latest") else { continue }
            do {
                let (data, response) = try await session.data(from:url)
                guard (response as? HTTPURLResponse)?.statusCode == 200, data.count < 2_000_000 else { throw Failure("Registro no disponible") }
                let version = try JSONDecoder().decode(Release.self,from:data).version
                guard Installation.stable(version) != nil else { throw Failure("Versión no reconocida") }
                latest[item.id] = version
            } catch { failed += 1 }
        }
        message = "Consulta de npm · " + Date().formatted(date:.omitted,time:.standard) + (failed > 0 ? " · Sin datos para \(failed)" : "")
    }
}

struct Providers: View {
    @ObservedObject var monitor: Monitor
    var body: some View {
        VStack(alignment:.leading,spacing:16) {
            HStack(spacing:12) {
                Image(systemName:"point.3.connected.trianglepath.dotted").font(.title).foregroundStyle(.tint)
                VStack(alignment:.leading,spacing:3) {
                    Text("Proveedores").font(.title2.bold())
                    Text(monitor.message).font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                if monitor.busy { ProgressView().controlSize(.small) }
                Button("Leer versiones") { monitor.scan(true) }
                    .help("Ejecuta --version de cada CLI detectada en una carpeta temporal")
                    .disabled(monitor.busy)
                Button("Buscar novedades…") { monitor.confirm = true }
                    .disabled(monitor.busy || !monitor.rows.contains { $0.version != nil && $0.package != nil })
            }
            ScrollView {
                VStack(spacing:10) {
                    ForEach(monitor.rows) { item in
                        VStack(alignment:.leading,spacing:7) {
                            HStack {
                                Circle().fill(item.path == nil ? Color.secondary : Color.green).frame(width:8,height:8)
                                Text(item.name).font(.headline)
                                Text(item.origin).font(.callout).foregroundStyle(.secondary)
                                Spacer()
                                if let v = item.version {
                                    Text(v).font(.system(.body,design:.monospaced)).textSelection(.enabled)
                                    if let newest = monitor.latest[item.id] {
                                        Text("npm \(newest) · " + Installation.status(installed:v,latest:newest))
                                            .font(.caption).foregroundStyle(.secondary)
                                    }
                                } else if item.path != nil {
                                    Text(monitor.probed ? "Versión desconocida" : "Sin consultar").foregroundStyle(.secondary)
                                }
                            }
                            Text(item.capabilities).font(.callout).foregroundStyle(.secondary)
                            if let path = item.path {
                                HStack {
                                    Text(path).font(.system(.caption,design:.monospaced)).lineLimit(1)
                                        .truncationMode(.middle).help(path).textSelection(.enabled)
                                    Spacer()
                                    Button("Mostrar en Finder") {
                                        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath:path)])
                                    }.controlSize(.small)
                                }
                            }
                        }.padding(14).background(.background,in:RoundedRectangle(cornerRadius:13))
                    }
                }
            }
            Text("Una CLI localizada no confirma acceso al modelo ni cuota. La versión estable de npm es orientativa. Actualiza las apps y extensiones desde su origen.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
        }.padding(22)
        .onAppear { if monitor.rows.isEmpty { monitor.scan(false) } }
        .alert("¿Consultar el registro público de npm?",isPresented:$monitor.confirm) {
            Button("Cancelar",role:.cancel){}
            Button("Consultar"){ Task { await monitor.compare() } }
        } message: {
            Text("Se consultarán los nombres de los paquetes detectados con versión conocida. No se envían rutas, versiones instaladas ni datos del proyecto. No se instalará nada.")
        }
    }
}

struct Diagnostics: View {
    @ObservedObject var monitor:Monitor
    var body: some View {
        TabView {
            Providers(monitor:monitor).tabItem { Label("Proveedores",systemImage:"square.stack.3d.up") }
            ScrollView {
                Text(monitor.diagnostic).font(.system(.body,design:.monospaced)).textSelection(.enabled)
                    .frame(maxWidth:.infinity,alignment:.leading).padding(24)
            }.tabItem { Label("Legion",systemImage:"terminal") }
        }.padding(12).frame(minWidth:760,minHeight:550)
    }
}
