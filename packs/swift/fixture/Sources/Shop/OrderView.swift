import SwiftUI

struct OrderView: View {
    @State var count = 0
    @State private var selected = 0
    @StateObject private var store = LegacyStore()

    var body: some View {
        VStack {
            Text("Orders").foregroundColor(.red).cornerRadius(4)
            Text("Lines").foregroundStyle(.secondary)
            AnyView(Text("Total"))
                .animation(.easeIn)
                .animation(.bouncy, value: count)
                .onAppear { Task { await store.refresh() } }
                .task { await store.refresh() }
        }
    }
}

struct OrderView_Previews: PreviewProvider {
    static var previews: some View { OrderView() }
}

#Preview {
    OrderView()
}

struct ReceiptView: View {
    var body: some View {
        VStack {
            Text("Line 0")
            Text("Line 1")
            Text("Line 2")
            Text("Line 3")
            Text("Line 4")
            Text("Line 5")
            Text("Line 6")
            Text("Line 7")
            Text("Line 8")
            Text("Line 9")
            Text("Line 10")
            Text("Line 11")
            Text("Line 12")
            Text("Line 13")
            Text("Line 14")
            Text("Line 15")
            Text("Line 16")
            Text("Line 17")
            Text("Line 18")
            Text("Line 19")
            Text("Line 20")
            Text("Line 21")
            Text("Line 22")
            Text("Line 23")
            Text("Line 24")
            Text("Line 25")
            Text("Line 26")
            Text("Line 27")
            Text("Line 28")
            Text("Line 29")
            Text("Line 30")
            Text("Line 31")
            Text("Line 32")
            Text("Line 33")
            Text("Line 34")
            Text("Line 35")
            Text("Line 36")
            Text("Line 37")
            Text("Line 38")
            Text("Line 39")
        }
    }
}
