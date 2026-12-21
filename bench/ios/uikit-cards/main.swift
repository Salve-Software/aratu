/// UIKit arm of `examples/cards`: a `UICollectionView` whose diffable data source animates the
/// changes, as `UICollectionViewDiffableDataSource` does by itself.
import UIKit

final class Card: UICollectionViewCell {
    private let number = UILabel()

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentView.layer.cornerRadius = 14
        number.font = .systemFont(ofSize: 22, weight: .bold)
        number.textColor = .white
        number.textAlignment = .center
        contentView.addSubview(number)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        number.frame = contentView.bounds
    }

    func show(_ card: Int) {
        number.text = String(card)
        contentView.backgroundColor = Palette.faces[card % Palette.faces.count]
    }
}

final class Cards: UIViewController {
    private var table = Table(Int(option("--count") ?? 60))
    private var source: UICollectionViewDiffableDataSource<Int, Int>?

    override func viewDidLoad() {
        let layout = UICollectionViewFlowLayout()
        layout.itemSize = CGSize(width: 66, height: 66)
        (layout.minimumLineSpacing, layout.minimumInteritemSpacing) = (10, 10)
        layout.sectionInset = UIEdgeInsets(top: 16, left: 16, bottom: 16, right: 16)
        let grid = UICollectionView(frame: view.bounds, collectionViewLayout: layout)
        grid.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(grid)
        let cell = UICollectionView.CellRegistration<Card, Int> { cell, _, card in cell.show(card) }
        source = UICollectionViewDiffableDataSource(collectionView: grid) { grid, path, card in
            grid.dequeueConfiguredReusableCell(using: cell, for: path, item: card)
        }
        show(animated: false)
        Timer.scheduledTimer(withTimeInterval: pace, repeats: true) { [weak self] _ in
            self?.table.deal()
            self?.show(animated: true)
        }
    }

    private func show(animated: Bool) {
        var now = NSDiffableDataSourceSnapshot<Int, Int>()
        now.appendSections([0])
        now.appendItems(table.cards)
        source?.apply(now, animatingDifferences: animated)
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        announceFirstFrame()
    }
}

final class Scene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo: UISceneSession, options: UIScene.ConnectionOptions) {
        window = UIWindow(windowScene: scene as! UIWindowScene)
        window?.rootViewController = Cards()
        window?.makeKeyAndVisible()
    }
}

final class Delegate: UIResponder, UIApplicationDelegate {
    func application(
        _: UIApplication, configurationForConnecting session: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let scene = UISceneConfiguration(name: nil, sessionRole: session.role)
        scene.delegateClass = Scene.self
        return scene
    }
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(Delegate.self))
