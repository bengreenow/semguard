import XCTest
@testable import Shop

final class OrderTests: XCTestCase {
    func testTotal() throws {
        let order = try! JSONDecoder().decode(Order.self, from: Data("{\"lines\":[1]}".utf8))
        print(order.note!)
        XCTAssertEqual(order.total(), 1)
    }
}
