/// Native arm of `examples/article`: a `UITextView` with all of the text, laid out by TextKit 2
/// where it shows, or with `--labels` a `UILabel` for each title and paragraph in a scroll view.
import UIKit

let margin: CGFloat = 20
let gap: CGFloat = 16
let written = Array("At noon the mud is warm and nothing moves. ")
let ink = color(0x1e293b)
let attributes: [NSAttributedString.Key: Any] = {
    let style = NSMutableParagraphStyle()
    (style.minimumLineHeight, style.maximumLineHeight) = (26, 26)
    return [.font: UIFont.systemFont(ofSize: 17), .foregroundColor: ink, .paragraphStyle: style]
}()

final class Article: UIViewController {
    let count = Int(option("--count") ?? 200)
    let edits = CommandLine.arguments.contains("--edit")
    let page: UIScrollView
    var labels: [UILabel] = []
    var thrower: Thrower?
    var link: CADisplayLink?
    var typed = 0

    init() {
        page = CommandLine.arguments.contains("--labels") ? UIScrollView() : UITextView()
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        view.backgroundColor = .white
        page.contentInsetAdjustmentBehavior = .never
        view.addSubview(page)
        if let text = page as? UITextView {
            text.isEditable = edits
            text.textContainer.lineFragmentPadding = 0
            let whole = (0..<count).map(paragraph).joined(separator: "\n\n")
            text.attributedText = NSAttributedString(string: whole, attributes: attributes)
        } else {
            fill()
        }
        thrower = option("--fling").map { Thrower(page, speed: $0) }
        if edits {
            link = CADisplayLink(target: self, selector: #selector(write))
            link?.add(to: .main, forMode: .common)
        }
    }

    /// A label for each title and each paragraph, one under the other.
    func fill() {
        for index in 0..<count {
            if index % section == 0 {
                let title = UILabel()
                title.font = .systemFont(ofSize: 24, weight: .bold)
                title.textColor = color(0x0f172a)
                title.text = "\(index / section + 1). The tide"
                labels.append(title)
            }
            let label = UILabel()
            label.numberOfLines = 0
            label.attributedText = NSAttributedString(string: paragraph(index), attributes: attributes)
            labels.append(label)
        }
        labels.forEach(page.addSubview)
    }

    /// Writes a character before the first line, on every refresh.
    @objc func write() {
        guard let text = page as? UITextView else { return }
        let next = String(written[typed % written.count])
        text.textStorage.replaceCharacters(
            in: NSRange(location: typed, length: 0),
            with: NSAttributedString(string: next, attributes: attributes))
        typed += 1
    }

    override func viewDidLayoutSubviews() {
        page.frame = view.bounds
        let safe = view.safeAreaInsets
        let edges = UIEdgeInsets(
            top: safe.top + margin, left: margin, bottom: safe.bottom + margin, right: margin)
        if let text = page as? UITextView {
            text.textContainerInset = edges
            return
        }
        let wide = CGSize(width: view.bounds.width - 2 * margin, height: .greatestFiniteMagnitude)
        var top = edges.top
        for label in labels {
            let height = label.sizeThatFits(wide).height
            label.frame = CGRect(x: margin, y: top, width: wide.width, height: height)
            top += height + gap
        }
        page.contentSize = CGSize(width: view.bounds.width, height: top - gap + edges.bottom)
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
        window?.rootViewController = Article()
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
