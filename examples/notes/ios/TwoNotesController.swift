import Notes
import UIKit

/// Two screens of Aratu, one under the other. What is written in one is in the list of the other.
final class TwoNotesController: UIViewController {
    override func viewDidLoad() {
        super.viewDidLoad()
        title = "Two at once"
        view.backgroundColor = .systemBackground
        let both = UIStackView()
        both.axis = .vertical
        both.distribution = .fillEqually
        both.spacing = 1
        both.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(both)
        NSLayoutConstraint.activate([
            both.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            both.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            both.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            both.trailingAnchor.constraint(equalTo: view.trailingAnchor),
        ])
        for _ in 0..<2 {
            let notes = AratuViewController()
            addChild(notes)
            both.addArrangedSubview(notes.view)
            notes.didMove(toParent: self)
        }
    }
}
