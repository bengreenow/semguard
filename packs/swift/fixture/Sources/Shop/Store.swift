import Foundation
import SwiftUI

final class LegacyStore: ObservableObject, @unchecked Sendable {
    @Published var orders: [Order] = []
    var cache: [Int]!

    func refresh() async {
        DispatchQueue.main.async { self.orders = [] }
        let semaphore = DispatchSemaphore(value: 0)
        semaphore.signal()
        try? await Task.sleep(nanoseconds: 1_000)
        try? await Task.sleep(for: .seconds(1))
        await Task.yield()
        Task.detached { }
    }
}

@Observable
final class Store {
    @ObservationIgnored @AppStorage("token") var token = ""
    var orders: [Order] = []
}

@MainActor
@Observable
final class Cart {
    var orders: [Order] = []
}
