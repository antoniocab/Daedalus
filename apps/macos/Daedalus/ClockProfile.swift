import Foundation

// Private to the bundled clock. Value and recovery marker are one atomic record.
struct ClockProfile {
    enum Issue: Error { case changed, invalid }
    enum Mode: String, Codable {
        case temporary, restore, keep12, keep24, inspect
        var persistent: Bool { self == .keep12 || self == .keep24 }
    }
    struct State: Codable, Equatable {
        var hours = 12
        var revision = UUID(uuid: (0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0))
        var previous: Int?
    }
    struct Plan: Codable {
        let expected: State
        let mode: Mode
        var revision = UUID()
    }
    let directory: URL
    private var file: URL { directory.appendingPathComponent("clock-format.json") }

    func read() throws -> State {
        guard FileManager.default.fileExists(atPath:file.path) else { return State() }
        let state = try JSONDecoder().decode(State.self, from:Data(contentsOf:file))
        guard [12,24].contains(state.hours),
              state.previous == nil || (state.previous == 12 && state.hours == 24)
            else { throw Issue.invalid }
        return state
    }

    // All writers, including the manual checkbox, serialize on the same
    // directory and compare the full approved snapshot before replacement.
    func update(_ expected:State, mode:Mode, revision:UUID) throws -> State {
        let fd = open(directory.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW)
        guard fd >= 0 else { throw Issue.invalid }
        defer { close(fd) }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else { throw Issue.changed }
        guard try read() == expected, revision != expected.revision else { throw Issue.changed }
        let next: State
        switch mode {
        case .temporary:
            guard expected.hours == 12, expected.previous == nil else { throw Issue.changed }
            next = State(hours:24,revision:revision,previous:expected.hours)
        case .restore:
            guard let prior = expected.previous, expected.hours == 24 else { throw Issue.changed }
            next = State(hours:prior,revision:revision)
        case .keep12, .keep24:
            next = State(hours:mode == .keep12 ? 12 : 24,revision:revision)
        case .inspect: throw Issue.invalid
        }
        try JSONEncoder().encode(next).write(to:file,options:.atomic)
        guard try read() == next else { throw Issue.changed }
        return next
    }
}
