//===----------------------------------------------------------------------===//
//
// This source file is part of the Shop example.
//
//===----------------------------------------------------------------------===//

import Foundation

struct Order: Codable {
    var lines: [Int]
    var note: String?

    func total() -> Int {
        lines.reduce(0, +)
    }

    func noted() -> String {
        note!.trimmingCharacters(in: .whitespaces)
    }

    func safelyNoted() -> String {
        note ?? ""
    }

    static func decoded(from data: Data) -> Order {
        let order = try! JSONDecoder().decode(Order.self, from: data)
        return order as! Order
    }

    static func load(from data: Data) -> Order? {
        do {
            return try JSONDecoder().decode(Order.self, from: data)
        } catch {}
        return nil
    }

    func describe() -> String {
        print("order")
        let text = String(format: "%.2f", 1.0)
        let today = Date()
        let then = Date(timeIntervalSince1970: 0)
        let label = NSLocalizedString("order", comment: "")
        return text.replacingOccurrences(of: "a", with: "b") + label + "\(today) \(then)"
    }
}

struct Line {
    var cents: Int
}
