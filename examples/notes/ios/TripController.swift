import Notes
import SwiftUI
import UIKit

/// Shows the notes from a table: pushed, as a sheet, two at once, and from SwiftUI.
final class TripController: UITableViewController {
    private enum Row: CaseIterable {
        case packingList, allNotes, sheet, two, swiftUI
    }

    private var packingList = "None yet"

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "Trip to the coast"
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "row")
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        Row.allCases.count
    }

    override func tableView(
        _ tableView: UITableView, cellForRowAt indexPath: IndexPath
    ) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "row", for: indexPath)
        var content = UIListContentConfiguration.valueCell()
        content.text = name(of: Row.allCases[indexPath.row])
        if Row.allCases[indexPath.row] == .packingList {
            content.secondaryText = packingList
        }
        cell.contentConfiguration = content
        cell.accessoryType = .disclosureIndicator
        return cell
    }

    private func name(of row: Row) -> String {
        switch row {
        case .packingList: "Packing list"
        case .allNotes: "All notes"
        case .sheet: "Notes in a sheet"
        case .two: "Two at once"
        case .swiftUI: "Notes in SwiftUI"
        }
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        switch Row.allCases[indexPath.row] {
        case .packingList: pickPackingList()
        case .allNotes: navigationController?.pushViewController(AratuViewController(), animated: true)
        case .sheet: present(AratuViewController(), animated: true)
        case .two: navigationController?.pushViewController(TwoNotesController(), animated: true)
        case .swiftUI:
            navigationController?.pushViewController(
                UIHostingController(rootView: TripView()), animated: true)
        }
    }

    // It opens with a value, and tells what was chosen.
    private func pickPackingList() {
        let notes = AratuViewController(value: ["picks": true])
        notes.onAnswer = { [weak self] answer in
            guard let self, let note = answer as? String else { return }
            packingList = note
            tableView.reloadData()
            navigationController?.popToViewController(self, animated: true)
        }
        navigationController?.pushViewController(notes, animated: true)
    }
}
