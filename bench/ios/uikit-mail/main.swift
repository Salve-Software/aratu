/// Native arm of `examples/mail`: a `UITableView` with reused cells laid out by hand and a fixed row
/// height, and a message pushed by a `UINavigationController`.
import UIKit

func label(_ size: CGFloat, _ color: UIColor, _ weight: UIFont.Weight = .regular) -> UILabel {
    let label = UILabel()
    label.font = .systemFont(ofSize: size, weight: weight)
    label.textColor = color
    return label
}

final class Face: UIView {
    let initials = label(16, .white, .bold)

    override init(frame: CGRect) {
        super.init(frame: frame)
        initials.textAlignment = .center
        layer.cornerRadius = 22
        addSubview(initials)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() { initials.frame = bounds }

    func show(_ index: Int) {
        backgroundColor = Message.face(index)
        initials.text = Message.initials(index)
    }
}

final class Entry: UITableViewCell {
    static let height: CGFloat = 88

    let face = Face()
    let dot = UIView()
    let sender = label(16, Palette.ink, .bold)
    let time = label(13, Palette.muted)
    let subject = label(14, Palette.ink)
    let preview = label(14, Palette.muted)
    let line = UIView()

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        dot.backgroundColor = Palette.accent
        dot.layer.cornerRadius = 4
        line.backgroundColor = Palette.line
        let selected = UIView()
        selected.backgroundColor = Palette.line
        selectedBackgroundView = selected
        [face, dot, sender, time, subject, preview, line].forEach(contentView.addSubview)
    }

    required init?(coder: NSCoder) { fatalError() }

    func show(_ index: Int, unread: Bool) {
        face.show(index)
        dot.isHidden = !unread
        sender.text = Message.sender(index)
        time.text = Message.time(index)
        subject.text = Message.subject(index)
        preview.text = Message.preview(index)
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let width = contentView.bounds.width
        let left: CGFloat = 68
        let right = width - 12
        let when = time.sizeThatFits(bounds.size)
        face.frame = CGRect(x: 12, y: 12, width: 44, height: 44)
        dot.frame = CGRect(x: left, y: 18, width: 8, height: 8)
        let from = dot.isHidden ? left : left + 14
        time.frame = CGRect(x: right - when.width, y: 14, width: when.width, height: 16)
        sender.frame = CGRect(x: from, y: 12, width: time.frame.minX - 6 - from, height: 20)
        subject.frame = CGRect(x: left, y: 34, width: right - left, height: 18)
        preview.frame = CGRect(x: left, y: 54, width: right - left, height: 18)
        line.frame = CGRect(x: 0, y: Self.height - 1, width: width, height: 1)
    }
}

final class Inbox: UIViewController, UITableViewDataSource, UITableViewDelegate {
    let table = UITableView(frame: .zero, style: .plain)
    let bar = UIView()
    let name = label(32, Palette.ink, .bold)
    let unread = label(14, Palette.muted)
    var opened = Set<Int>()
    var thrower: Thrower?

    override func viewDidLoad() {
        view.backgroundColor = .white
        bar.backgroundColor = Palette.bar
        name.text = "Inbox"
        table.dataSource = self
        table.delegate = self
        table.rowHeight = Entry.height
        table.separatorStyle = .none
        table.contentInsetAdjustmentBehavior = .never
        table.register(Entry.self, forCellReuseIdentifier: "entry")
        [table, bar, name, unread].forEach(view.addSubview)
        count()
        thrower = option("--fling").map { Thrower(table, speed: $0) }
        if let every = option("--pages") { turn(every / 1_000, 0) }
    }

    /// Opens a message or goes back from it, over and over.
    func turn(_ every: Double, _ step: Int) {
        DispatchQueue.main.asyncAfter(deadline: .now() + every) { [self] in
            if step % 2 == 0 {
                navigationController?.pushViewController(Reading(step / 2), animated: true)
            } else {
                navigationController?.popViewController(animated: true)
            }
            turn(every, step + 1)
        }
    }

    override func viewDidLayoutSubviews() {
        let (top, width) = (view.safeAreaInsets.top, view.bounds.width)
        name.frame = CGRect(x: 16, y: top + 16, width: width - 32, height: 40)
        unread.frame = CGRect(x: 16, y: top + 58, width: width - 32, height: 18)
        bar.frame = CGRect(x: 0, y: 0, width: width, height: top + 88)
        let below = bar.frame.maxY
        table.frame = CGRect(x: 0, y: below, width: width, height: view.bounds.height - below)
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        if let selected = table.indexPathForSelectedRow {
            table.deselectRow(at: selected, animated: animated)
        }
        announceFirstFrame()
    }

    func count() { unread.text = "\(Message.count - opened.count) unread" }

    func tableView(_ table: UITableView, numberOfRowsInSection: Int) -> Int { Message.count }

    func tableView(_ table: UITableView, cellForRowAt at: IndexPath) -> UITableViewCell {
        let cell = table.dequeueReusableCell(withIdentifier: "entry", for: at) as! Entry
        cell.show(at.row, unread: !opened.contains(at.row))
        return cell
    }

    func tableView(_ table: UITableView, didSelectRowAt at: IndexPath) {
        opened.insert(at.row)
        count()
        (table.cellForRow(at: at) as? Entry)?.show(at.row, unread: false)
        navigationController?.pushViewController(Reading(at.row), animated: true)
    }
}

final class Reading: UIViewController {
    let index: Int
    let bar = UIView()
    let back = UIButton(type: .system)
    let pages = UIScrollView()
    let subject = label(26, Palette.ink, .bold)
    let face = Face()
    let sender = label(16, Palette.ink, .bold)
    let to = label(14, Palette.muted)
    let time = label(13, Palette.muted)
    var paragraphs: [UILabel] = []

    init(_ index: Int) {
        self.index = index
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        view.backgroundColor = .white
        bar.backgroundColor = Palette.bar
        back.setTitle("‹ Inbox", for: .normal)
        back.titleLabel?.font = .systemFont(ofSize: 17)
        back.addAction(UIAction { [weak self] _ in
            self?.navigationController?.popViewController(animated: true)
        }, for: .touchUpInside)
        subject.text = Message.subject(index)
        subject.numberOfLines = 0
        face.show(index)
        sender.text = Message.sender(index)
        to.text = "to me"
        time.text = Message.time(index)
        let style = NSMutableParagraphStyle()
        style.minimumLineHeight = 25
        style.maximumLineHeight = 25
        paragraphs = Message.body(index).map { text in
            let paragraph = label(17, Palette.body)
            paragraph.numberOfLines = 0
            paragraph.attributedText = NSAttributedString(
                string: text, attributes: [.paragraphStyle: style])
            return paragraph
        }
        pages.contentInsetAdjustmentBehavior = .never
        ([subject, face, sender, to, time] + paragraphs).forEach(pages.addSubview)
        [pages, bar, back].forEach(view.addSubview)
    }

    override func viewDidLayoutSubviews() {
        let (top, width) = (view.safeAreaInsets.top, view.bounds.width)
        bar.frame = CGRect(x: 0, y: 0, width: width, height: top + 48)
        back.frame = CGRect(x: 8, y: top + 4, width: 80, height: 40)
        let below = bar.frame.maxY
        pages.frame = CGRect(x: 0, y: below, width: width, height: view.bounds.height - below)
        let wide = CGSize(width: width - 40, height: .greatestFiniteMagnitude)
        var y: CGFloat = 20
        func put(_ label: UILabel) {
            label.frame = CGRect(x: 20, y: y, width: wide.width, height: label.sizeThatFits(wide).height)
            y = label.frame.maxY + 16
        }
        put(subject)
        let when = time.sizeThatFits(wide)
        face.frame = CGRect(x: 20, y: y, width: 44, height: 44)
        sender.frame = CGRect(x: 76, y: y + 3, width: wide.width - 56 - when.width, height: 20)
        to.frame = CGRect(x: 76, y: y + 23, width: wide.width - 56 - when.width, height: 18)
        time.frame = CGRect(x: width - 20 - when.width, y: y + 14, width: when.width, height: 16)
        y += 60
        paragraphs.forEach(put)
        pages.contentSize = CGSize(width: width, height: y + view.safeAreaInsets.bottom + 4)
    }
}

final class Scene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo: UISceneSession, options: UIScene.ConnectionOptions) {
        let root = UINavigationController(rootViewController: Inbox())
        root.isNavigationBarHidden = true
        window = UIWindow(windowScene: scene as! UIWindowScene)
        window?.rootViewController = root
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
