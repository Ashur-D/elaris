// SPDX-License-Identifier: GPL-3.0-only

import SwiftUI

@available(macOS 12.0, *)
@MainActor
func elarisRegisterViews(_ views: inout ElarisViewRegistry) {
    views.register("DevToolsTabs") { model in
        DevToolsTabs(selection: model.text)
    }
    views.register("GalleryPalette") { model in
        GalleryPalette(selection: Int(model.props) ?? 0) { model.send(String($0)) }
    }
}

@available(macOS 12.0, *)
private struct GalleryPalette: View {
    private static let names = ["Ember", "Lagoon", "Iris"]
    private static let colors: [[Color]] = [
        [.indigo, .pink, .orange], [.blue, .teal, .mint], [.indigo, .purple, .pink]
    ]

    let selection: Int
    let select: (Int) -> Void

    var body: some View {
        HStack(spacing: 8) {
            ForEach(Self.names.indices, id: \.self) { index in
                Button { select(index) } label: {
                    RoundedRectangle(cornerRadius: 7)
                        .fill(LinearGradient(colors: Self.colors[index], startPoint: .topLeading, endPoint: .bottomTrailing))
                        .frame(maxWidth: .infinity)
                        .frame(height: 30)
                        .overlay {
                            if index == selection {
                                Image(systemName: "checkmark.circle.fill")
                                    .font(.system(size: 17, weight: .semibold))
                                    .foregroundStyle(.white)
                                    .shadow(radius: 2)
                            }
                        }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Self.names[index])
                .accessibilityAddTraits(index == selection ? .isSelected : [])
                .help(Self.names[index])
            }
        }
    }
}
