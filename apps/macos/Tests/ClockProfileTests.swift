import Foundation

@main
struct ClockProfileTests {
    static func main() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: dir) }
        let profile = ClockProfile(directory: dir)
        let initial = try profile.read()
        let temporary = try profile.update(initial, mode: .temporary, revision: UUID())
        precondition(temporary.hours == 24 && temporary.previous == 12)
        let restored = try profile.update(temporary, mode: .restore, revision: UUID())
        precondition(restored.hours == 12 && restored.previous == nil)
        do {
            _ = try profile.update(temporary, mode: .keep24, revision: UUID())
            preconditionFailure("Accepted a stale revision")
        } catch ClockProfile.Issue.changed {}
        print("LEGION_TEST_OK")
    }
}
