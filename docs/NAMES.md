# What it is called here

The names of SwiftUI, Compose, Flutter, React Native and the web, and what each leads to in Aratu.
`aratu docs <word>` looks a word up here too, as in `aratu docs VStack`. A row without a name of its
own is for what there is not.

| Here | SwiftUI | Compose | Flutter | React Native | the web | To know |
| --- | --- | --- | --- | --- | --- | --- |
| `column` | VStack, LazyVStack, Group | Column | Column, Container | View | div, flex-direction, display: flex | |
| `row` | HStack, LazyHStack | Row | Row | | flex-row, inline-flex | |
| `absolute` | ZStack, overlay modifier | Box, BoxWithConstraints | Stack, Positioned | absoluteFill, StyleSheet.absoluteFillObject | position, position: absolute, inset | What is `absolute` covers the children before it. A `Stack` is one of screens here. |
| `relative` | zIndex | zIndex | | zIndex | z-index, position: relative | There are no numbers: a later child is over an earlier one, and `relative` paints one over those before it. |
| `child` | ViewBuilder, @ViewBuilder | content lambda | child, children | children, Fragment, props.children | | `child` returns the parent: `page = page.child(…)` in a loop. |
| `Element` | View protocol, some View, body | @Composable, Composable | Widget, StatelessWidget, StatefulWidget, BuildContext | component, JSX, React.FC, props | | A component is a function that returns an `Element`. It runs once: what changes is read in closures. |
| `justify` | Spacer | Spacer, Arrangement | Spacer, MainAxisAlignment, mainAxisAlignment | justifyContent | justify-content, space-between, space-around, space-evenly, flex-end | A spacer between two of many children is `column().flex(1.0)`. |
| `align` | HorizontalAlignment, VerticalAlignment, .leading, .trailing | Alignment, verticalAlignment, horizontalAlignment, CenterVertically | CrossAxisAlignment, crossAxisAlignment | alignItems | align-items, center_y, items-center | By default children are as wide as their column, or as tall as their row. |
| `align_self` | | | Align | alignSelf | align-self | |
| `center` | | Alignment.Center, contentAlignment | Center | | place-items, place-content, text center | It centers on both axes. In a row, `align(Align::Center)` centers down only. |
| `gap` | spacing | Arrangement.spacedBy, spacedBy | spacing | | gap, row-gap, column-gap | |
| `flex` | maxWidth: .infinity, layoutPriority | weight, Modifier.weight | Expanded, Flexible | flex, flex: 1 | flex-grow, flex: 1 | |
| `shrink` | fixedSize | | | flexShrink | flex-shrink | |
| `wrap` | FlowLayout | FlowRow, FlowColumn | Wrap | flexWrap | flex-wrap | |
| | LazyVGrid, LazyHGrid, Grid, GridItem | LazyVerticalGrid, GridCells | GridView, SliverGrid | numColumns | grid, display: grid, grid-template-columns | There is no grid. A few cells are a row that wraps, and many a `list` whose rows have a `row` of cells. |
| `reverse` | | | | | row-reverse, column-reverse, order | |
| `size` | frame | Modifier.size | SizedBox, ConstrainedBox, BoxConstraints | | | In points, with a point: `48.0`. |
| `width_fraction` | containerRelativeFrame | fillMaxWidth | FractionallySizedBox, double.infinity | width: '100%' | width: 100%, percent, percentage, %, vw | A share from 0 to 1, and not a text such as `"50%"`. |
| `fill` | | fillMaxSize, matchParentSize | SizedBox.expand, StackFit.expand | | height: 100%, 100vh | |
| `padding_top` | padding(.top) | padding(top) | EdgeInsets.only | paddingTop, paddingBottom, paddingLeft, paddingRight | padding-top, padding-bottom, padding-left, padding-right | There is one for each side. Of two that set the same side the later one counts. |
| `padding_horizontal` | padding(.horizontal), padding(.vertical) | padding(horizontal) | EdgeInsets.symmetric | paddingHorizontal, paddingVertical | padding-inline, padding-block | |
| `padding_edges` | safeAreaPadding | PaddingValues | EdgeInsets, Padding | | | It sets all sides, as with what the phone covers: `.padding_edges(safe_area)`. |
| `margin_edges` | | | margin | marginTop, marginRight, marginBottom, marginLeft, marginHorizontal | margin-top, margin-right, margin-bottom, margin-left, margin-inline | Between children, a `gap` of their parent is less code. |
| `margin_auto` | | | | | margin: auto, margin: 0 auto | |
| `offset` | | graphicsLayer, translationX, translationY | Transform.translate, Transform | translateX, translateY, transform | transform, translate | |
| `measure` | GeometryReader, onGeometryChange, GeometryProxy | onSizeChanged, onGloballyPositioned | LayoutBuilder, RenderBox | onLayout, measureInWindow | ResizeObserver, getBoundingClientRect | |
| `window_size` | UIScreen.main.bounds | LocalConfiguration, screenWidthDp | MediaQuery, MediaQuery.of | Dimensions, useWindowDimensions | @media, innerWidth, innerHeight | |
| `safe_area` | safeAreaInset, ignoresSafeArea, safeAreaInsets | WindowInsets, systemBarsPadding, imePadding, statusBarsPadding, navigationBarsPadding | SafeArea, viewInsets, resizeToAvoidBottomInset | useSafeAreaInsets, SafeAreaProvider | env(safe-area-inset-top), safe-area-inset | A `page` keeps clear of it by itself. Else the function is given, `.padding_edges(safe_area)`, which follows the keyboard too. |
| `scroll` | ScrollView | verticalScroll, rememberScrollState | SingleChildScrollView, CustomScrollView | ScrollView | overflow-y, overflow: scroll, overflow: auto | |
| `horizontal_scroll` | | horizontalScroll, LazyRow | | horizontal | overflow-x | A long one is `list(…).horizontal()`. |
| `list_of` | List | LazyColumn, RecyclerView | ListView, ListView.builder, SliverList | FlatList, VirtualizedList, FlashList | ul, virtual list | `list` and `measured_list` give a row its index, for tens of thousands of rows. |
| `each` | ForEach, Identifiable | items, itemsIndexed, forEach | map toList, ValueKey, Key | map, key, keyExtractor, renderItem | | The child gets a signal of its item, to be read where it is shown. |
| `section_list` | Section, pinnedViews | stickyHeader | SliverPersistentHeader | SectionList, stickyHeaderIndices | position: sticky, sticky | |
| `paged` | PageTabViewStyle, scrollTargetBehavior | HorizontalPager, VerticalPager | PageView, PageController | pagingEnabled, carousel, snapToInterval | scroll-snap, scroll-snap-type | |
| `in_sight` | onScrollVisibilityChange, onDisappear | onVisibilityChanged, onFirstVisible | VisibilityDetector | onViewableItemsChanged, viewabilityConfig | IntersectionObserver, checkVisibility | It is asked of an `element_ref`, which `reference` gives to the element: `let is_seen = film.in_sight(0.5);`. |
| `near_end` | infinite scroll, onScrollTargetVisibilityChange | LazyPagingItems, Paging | | onEndReached, onEndReachedThreshold | IntersectionObserver | An `effect` that reads the signal loads what comes next. |
| `anchored` | ScrollViewReader, scrollPosition | scrollToItem, rememberLazyListState | Scrollable.ensureVisible | scrollToIndex, initialScrollIndex | scrollIntoView | |
| `scroll_to` | scrollTo, setContentOffset | animateScrollTo, animateScrollToItem, smoothScrollToPosition | animateTo, jumpTo | scrollToOffset, scrollToEnd | scrollTo, behavior: smooth | `position.set` is there at once. Past the end is the end: `f64::MAX`. |
| `scroll_to_top` | scrollsToTop | | | useScrollToTop | | A tap on the status bar and a second one on a tab of a `tab_view` do it by themselves. |
| `position` | contentOffset | firstVisibleItemScrollOffset | ScrollController, ScrollNotification | onScroll, useAnimatedScrollHandler | scrollTop, onscroll | |
| `stick_to_end` | defaultScrollAnchor | reverseLayout | reverse: true | inverted, maintainVisibleContentPosition | | |
| `content_insets` | contentMargins, contentInset | contentPadding | | contentContainerStyle, contentInset | scroll-padding | |
| `refreshable` | refreshable, pull to refresh | PullToRefreshBox, SwipeRefresh, pullRefresh | RefreshIndicator | RefreshControl, onRefresh | | |
| `swipeable` | swipeActions, onDelete | SwipeToDismissBox, SwipeToDismiss | Dismissible, Slidable | Swipeable, swipe to delete | | |
| `reorderable` | onMove, EditButton | | ReorderableListView | DraggableFlatList | drag and drop, draggable | It is for a `list` with `keys`, and not for a `scroll` with `each`. |
| `stack` | NavigationStack, NavigationView, NavigationSplitView, navigationDestination | NavHost, NavController, rememberNavController, composable route | Navigator, MaterialPageRoute, GoRouter, MaterialApp | NavigationContainer, createNativeStackNavigator, createStackNavigator, useNavigation, expo-router | router, Routes | A screen is a value of an enum, and not an element. The app has one `Stack`, which it hands to its screens. |
| `push` | NavigationLink, NavigationPath.append | navigate, navController.navigate | Navigator.push, context.push, pushNamed | navigation.navigate, navigation.push, router.push, Link | a, href, history.pushState | |
| `go_back` | dismiss, presentationMode, popToRoot | popBackStack, navigateUp | Navigator.pop, maybePop | goBack, navigation.goBack, popToTop | history.back | The bar of a `page` has a button that does it. |
| `on_back` | | BackHandler, PredictiveBackHandler, OnBackPressedCallback | PopScope, WillPopScope | BackHandler, hardwareBackPress | | |
| `tab_view` | TabView, tabItem | NavigationBar, BottomNavigation, NavigationBarItem | BottomNavigationBar, CupertinoTabScaffold | createBottomTabNavigator, Tab.Navigator | | `tabs` is the same with a bar of your own. |
| `page` | NavigationStack content, Form | Scaffold | Scaffold, CupertinoPageScaffold | KeyboardAvoidingView, SafeAreaView | main | A bar with a title and a way back, and what scrolls under it, clear of the notch and of the keyboard. |
| `nav_bar` | navigationTitle, toolbar, ToolbarItem, navigationBarTitleDisplayMode | TopAppBar, CenterAlignedTopAppBar | AppBar, SliverAppBar | headerRight, headerTitle, options.title | header | A `page` has one, and scrolls what is under it. |
| `sheet` | presentationDetents, BottomSheet | ModalBottomSheet, BottomSheetScaffold | showModalBottomSheet, DraggableScrollableSheet, showBottomSheet | ActionSheetIOS, bottom-sheet, Drawer | | It is a child of the screen, and `is_open.set(true)` opens it. |
| `dialog` | alert, confirmationDialog, actionSheet | AlertDialog, Dialog | showDialog, AlertDialog, showCupertinoDialog | Alert, Alert.alert | dialog, confirm, window.confirm | It is a child of the screen, and `is_open.set(true)` opens it. Nothing shows if it is only called. |
| `overlay` | fullScreenCover, popover | Popup | OverlayEntry, OverlayPortal | Modal, Portal | position: fixed, createPortal, modal | |
| `menu` | Menu | DropdownMenu, DropdownMenuItem, ExposedDropdownMenuBox | PopupMenuButton, DropdownButton, showMenu | | select, option, dropdown | |
| `context_menu` | contextMenu | combinedClickable menu | CupertinoContextMenu | ContextMenu, long press menu | contextmenu, oncontextmenu | It takes what is held, and its items: `context_menu(row).item("Copy", copy)`. |
| `toast` | | Snackbar, SnackbarHost, Toast.makeText, SnackbarResult.ActionPerformed | SnackBar, SnackBarAction, ScaffoldMessenger | ToastAndroid | | With a button, a signal of `Toast::new("Deleted").action("Undo", undo)`. |
| `signal` | @State, State, @Observable, @StateObject, @ObservedObject | remember, mutableStateOf, MutableState, mutableStateListOf, StateFlow | setState, ValueNotifier, ChangeNotifier, notifyListeners, Riverpod | useState, useReducer, useRef, zustand, redux | data-state | Read with `get`, changed with `set` or `update`. Nothing runs again but the closures that read it. |
| `Signal` | @Binding, Binding, $value | value onValueChange, state hoisting | TextEditingController | value onChangeText, controlled | | A signal is `Copy`: hand it on, and both read and write the same value. |
| `binding` | Binding(get:set:), $book.title | | | controlled input | v-model | A signal of a part of something, for a field or a switch: `binding(read, write)`. |
| `memo` | computed property | derivedStateOf | | useMemo, useCallback, createSelector | | |
| `effect` | onChange, onReceive | LaunchedEffect, SideEffect, snapshotFlow | addListener, didUpdateWidget | useEffect, useLayoutEffect, subscribe | | It follows the signals that it reads: there is no list of them. To compute a value, use `memo`. |
| `on_cleanup` | onDisappear | DisposableEffect, onDispose | dispose, deactivate | componentWillUnmount, useEffect cleanup, unmount | | |
| `Element` | onAppear | LaunchedEffect(Unit) | | componentDidMount, useFocusEffect, mount | | The function of a screen runs once, as it opens: what is to be done then is written in it. |
| `context` | @Environment, @EnvironmentObject, environmentObject | CompositionLocal, CompositionLocalProvider, compositionLocalOf | Provider, InheritedWidget, Provider.of, context.watch | useContext, createContext, Context.Provider | | |
| `persisted` | @AppStorage, AppStorage, UserDefaults | DataStore, SharedPreferences | shared_preferences, Hive | AsyncStorage, MMKV, persist | localStorage, cookie | It is a signal. The same key gives the same one everywhere. |
| `saved` | @SceneStorage, SceneStorage | rememberSaveable, SavedStateHandle, onSaveInstanceState | RestorationMixin, restorationId | | sessionStorage | It is not on the disk: it only comes back if the system ended the app out of sight. `persisted` is kept. |
| `secret` | Keychain | EncryptedSharedPreferences, Keystore | flutter_secure_storage | SecureStore, react-native-keychain | | |
| `Database` | CoreData, SwiftData, @Model | Room, @Entity, @Dao | sqflite, drift | SQLite, WatermelonDB, Realm | indexedDB | A query is a signal that follows the changes: `database.live("SELECT …", ())`. |
| `Live` | @Query, @FetchRequest, NSFetchedResultsController | Flow, LiveData, PagingSource | watch, StreamBuilder | useLiveQuery, observe | liveQuery | The rows of `Database::live`. |
| `show` | if else in body, conditional | AnimatedVisibility, if in Composable | Visibility, Offstage | conditional rendering, &&, ternary | v-if | An `if` in the function of a screen decides once, as it opens. |
| `one_of` | switch in body | when in Composable, AnimatedContent | FutureBuilder, AsyncSnapshot | isLoading ternary, Suspense fallback | v-if v-else | It shows one of several states, such as loading, failed and there. |
| `hidden` | hidden | | | display: none | display: none, visibility, visibility: hidden | |
| `Element` | ViewModifier, modifier | Modifier | BoxDecoration, decoration | StyleSheet, StyleSheet.create, style, className, tailwind | class, stylesheet, selector | Properties are methods of the element. A style that is used often is a function that takes an element. |
| `text` | Text, Label | Text, BasicText | Text | Text | span, p, h1, label | |
| `rich` | AttributedString | AnnotatedString, buildAnnotatedString, SpanStyle | RichText, TextSpan, Text.rich | nested Text | strong, em, b | A `text` has no children. |
| `font_size` | font, .font(.system(size:)), Font.title | fontSize, sp, TextStyle, Typography | fontSize, TextStyle | fontSize | font-size, rem, em unit, font | It is for a text, and is not handed on by the box around it. The components `title`, `heading`, `body` and `caption` have sizes of the theme. |
| `weight` | fontWeight | fontWeight, FontWeight | fontWeight, FontWeight.bold | fontWeight | font-weight, bold | |
| `font` | Font.custom, fontDesign | fontFamily | fontFamily, GoogleFonts | fontFamily, useFonts | font-family, @font-face, monospace | |
| `color` | foregroundColor, foregroundStyle | contentColor, LocalContentColor | | | color, text-color, fill | |
| `max_lines` | lineLimit, truncationMode | maxLines, TextOverflow, overflow = Ellipsis | maxLines, TextOverflow.ellipsis | numberOfLines, ellipsizeMode | line-clamp, text-overflow, ellipsis, white-space: nowrap | |
| `max_text_scale` | dynamicTypeSize, maximumContentSizeCategory | LocalDensity, fontScale | TextScaler.clamp, withClampedTextScaling | maxFontSizeMultiplier, allowFontScaling | text-size-adjust | For what has no room to grow, such as an icon in a bar. The components do it by themselves. |
| `text_align` | multilineTextAlignment | textAlign | textAlign | textAlign | text-align | |
| `line_height` | lineSpacing | lineHeight | | lineHeight | line-height, leading | It is in points, and not a factor of the size. |
| `letter_spacing` | kerning, tracking | letterSpacing | letterSpacing | letterSpacing | letter-spacing | |
| `tabular_figures` | monospacedDigit | | FontFeature.tabularFigures | fontVariant | tabular-nums, font-variant-numeric | |
| `underline` | strikethrough, underline | TextDecoration, textDecoration | TextDecoration.lineThrough | textDecorationLine | text-decoration, line-through | It is a property of a `span`, in a `rich`. |
| `selectable` | textSelection | SelectionContainer | SelectableText, SelectionArea | selectable | user-select | |
| `icon` | Image(systemName:), SF Symbols, systemImage | Icon, Icons.Default, ImageVector | Icon, Icons, CupertinoIcons | Ionicons, MaterialIcons, vector-icons | svg, font-awesome | The usual ones are in `icons`, as `icon(icons::STAR)`, and `.filled()` fills one. Another is the text of an SVG: `const CRAB: Icon = Icon::new(include_str!("…/icons/crab.svg"));`. `Icon::system` has the ones of Apple, and shows nothing on other systems. |
| `image` | Image, AsyncImage, UIImage.animatedImage | Image, AsyncImage, painterResource, Coil, AnimatedImageDrawable | Image, Image.network, Image.asset, CachedNetworkImage | Image, FastImage, expo-image, source={{uri}} | img, src, background-image, picture, gif, apng | It has no size of its own: without one nothing shows. A file of the app is `image(include_bytes!("…/assets/dune.png"))`. A GIF, WebP or PNG with several frames moves. |
| `image_state` | AsyncImagePhase, phase | AsyncImagePainter.State, SubcomposeAsyncImage | loadingBuilder, errorBuilder, frameBuilder | onLoad, onError, onLoadEnd, defaultSource | onload, onerror | A signal of `Loading`, `Shown` or `Failed` |
| `preload_image` | prefetch | ImageLoader.enqueue | precacheImage | Image.prefetch, FastImage.preload | rel=preload, new Image() | What a list or a scroll element is about to show is loaded without it. |
| `fit` | scaledToFit, scaledToFill, aspectRatio(contentMode:), resizable | ContentScale, contentScale | BoxFit | resizeMode | object-fit, background-size | |
| `tint` | renderingMode, tint | colorFilter, ColorFilter.tint | | tintColor | mask-image color | |
| `canvas` | Canvas, Path, Shape, Chart, Swift Charts | Canvas, drawBehind, drawWithContent, DrawScope | CustomPaint, CustomPainter | Skia, react-native-svg, victory-native | canvas, getContext | |
| `Rgba` | Color, Color(red:green:blue:), UIColor | Color(0xFF), Color | Color, Colors, Colors.red | #ff0000, PlatformColor | hex color, rgba, rgb, hsl, red | There are no names of colors but `BLACK`, `WHITE` and `TRANSPARENT`. |
| `light_dark` | colorScheme, Color asset | isSystemInDarkTheme, dynamicColor | Brightness, platformBrightness, ThemeMode | useColorScheme, Appearance | prefers-color-scheme, light-dark(), dark mode, dark: | `appearance()` tells which one it is, in a closure. |
| `set_appearance` | preferredColorScheme | setDefaultNightMode | | Appearance.setColorScheme, StatusBar, barStyle | | |
| `hide_system_bars` | statusBarHidden, persistentSystemOverlays, prefersStatusBarHidden, prefersHomeIndicatorAutoHidden | WindowInsetsControllerCompat, hide(WindowInsetsCompat.Type.systemBars()), immersive mode, enableEdgeToEdge | SystemChrome.setEnabledSystemUIMode, SystemUiMode.immersive | StatusBar, StatusBar hidden, expo-status-bar, expo-navigation-bar | requestFullscreen, fullscreen | The icons of the bars are light or dark by the background of the app, by themselves. |
| `theme` | accentColor, Color.accentColor, .primary, .secondary, systemBackground | MaterialTheme, colorScheme.primary, onSurface, lightColorScheme | Theme.of, ThemeData, ColorScheme, primaryColor | useTheme, ThemeProvider | css variables, var(--primary), primary color | Given as a function, `.color(theme::accent)`, a color follows dark mode. |
| `background` | background, listRowBackground | Modifier.background, containerColor, Surface | ColoredBox, backgroundColor | backgroundColor | background-color, background, bg | |
| `gradient` | LinearGradient | Brush, Brush.verticalGradient | LinearGradient | expo-linear-gradient | linear-gradient | |
| `radius` | cornerRadius, clipShape, RoundedRectangle, Capsule, Circle | RoundedCornerShape, CircleShape, clip | BorderRadius, BorderRadius.circular, ClipRRect, ClipOval, CircleAvatar | borderRadius | border-radius, rounded | `corner_radius` takes the corners too, for one that differs. A circle has half of its size as its radius. What is inside is cut with `clip`. |
| `border` | border, strokeBorder, stroke | BorderStroke, Modifier.border | Border.all, BorderSide | borderWidth, borderColor | border, border-width, border-color, outline | |
| `border_edges` | | | | borderBottomWidth, borderTopWidth | border-bottom, border-top, border-left, border-right | |
| `shadow` | shadow | elevation, shadowElevation, tonalElevation | BoxShadow, elevation, Material | elevation, shadowColor, shadowOpacity, shadowRadius | box-shadow, drop-shadow | |
| `opacity` | | alpha, Modifier.alpha | Opacity, AnimatedOpacity, FadeTransition | | opacity | |
| `clip` | clipped | clipToBounds | ClipRect, clipBehavior | overflow: hidden | overflow, overflow: hidden | |
| `material` | .ultraThinMaterial, glassEffect, UIVisualEffectView, blur | Modifier.blur | BackdropFilter, ImageFilter.blur | BlurView | backdrop-filter, filter: blur, blur | It is what the system has behind its bars, and only Apple's has one: elsewhere the `background` shows. What is in an element cannot be blurred. |
| `button` | Button, buttonStyle | Button, TextButton, OutlinedButton, FilledTonalButton | ElevatedButton, TextButton, FilledButton, CupertinoButton | Button | button, type=submit, btn | Its own properties come first. For those of an element, `Element::from(button("Save")).width(200.0)`. |
| `icon_button` | | IconButton, IconToggleButton | IconButton | | | |
| `round_button` | buttonBorderShape | FloatingActionButton, FAB, FilledIconButton | FloatingActionButton | | | It is `absolute` at the corner of what it is over. |
| `button` | | ExtendedFloatingActionButton | | | | |
| `on_tap` | onTapGesture, TapGesture, action | clickable, onClick, combinedClickable | GestureDetector, InkWell, onTap, onPressed | onPress, Pressable, TouchableOpacity, TouchableHighlight, TouchableWithoutFeedback | onclick, click, addEventListener | `on_press` is something else: it is called as a finger goes down, and again as it goes up. Nothing shows the tap by itself: see `fade_on_press`. |
| `on_press` | isPressed, ButtonStyle.configuration | interactionSource, collectIsPressedAsState | onTapDown, onHighlightChanged | onPressIn, onPressOut | mousedown, mouseup | |
| `fade_on_press` | buttonStyle | ripple, indication | splashColor, highlightColor | activeOpacity, android_ripple | :active | For what you make to be tapped, such as a card: `card().fade_on_press().on_tap(open)`. Buttons and rows show it by themselves. |
| | onHover, hoverEffect | hoverable | MouseRegion, Tooltip | onHoverIn | hover, :hover, cursor, title attribute, tooltip | Nothing tells that a mouse is over an element. `on_press` tells that it is held. |
| `on_long_press` | onLongPressGesture, LongPressGesture | onLongClick | onLongPress | onLongPress, delayLongPress | contextmenu, oncontextmenu | |
| `on_double_tap` | onTapGesture(count: 2) | onDoubleClick | onDoubleTap | | dblclick, ondblclick | |
| `on_pan` | DragGesture, gesture | detectDragGestures, draggable, Modifier.draggable | onPanUpdate, onHorizontalDragUpdate, Draggable | PanResponder, Gesture.Pan, PanGestureHandler | dragstart, mousemove | |
| `on_touch` | predictedTouches | pointerInput, awaitPointerEvent, MotionPredictor | Listener, onPointerDown | onTouchStart, onStartShouldSetResponder, onResponderMove | touchstart, touchmove, pointerdown, pointermove, getPredictedEvents | `touch.ahead` is where the finger will be as the frame shows. |
| `zoomable` | MagnificationGesture, MagnifyGesture | transformable, detectTransformGestures | InteractiveViewer, ScaleGestureRecognizer | maximumZoomScale, Gesture.Pinch | pinch, touch-action | |
| `hit_test` | allowsHitTesting, contentShape | | IgnorePointer, AbsorbPointer, HitTestBehavior | pointerEvents, hitSlop | pointer-events, pointer-events: none | |
| `disabled` | disabled, isEnabled, isUserInteractionEnabled | enabled | onPressed: null | disabled, editable | disabled, fieldset, inert | Any element takes it, with all that is in it: `form.disabled(is_sending)`. |
| `on_press_outside` | | onDismissRequest | TapRegion, onTapOutside, barrierDismissible | click outside, onRequestClose | | |
| `haptic` | sensoryFeedback, UIImpactFeedbackGenerator | LocalHapticFeedback, performHapticFeedback, Vibrator | HapticFeedback | Vibration, expo-haptics, Haptics.impactAsync | navigator.vibrate | |
| `switch` | Toggle | Switch | Switch, SwitchListTile, CupertinoSwitch | Switch | checkbox toggle | |
| `checkbox` | | Checkbox, TriStateCheckbox | Checkbox, CheckboxListTile | | type=checkbox | |
| `radio_group` | Picker | RadioButton | Radio, RadioListTile | | type=radio | |
| `segmented` | SegmentedPickerStyle, .pickerStyle(.segmented) | SegmentedButton, TabRow | SegmentedButton, CupertinoSlidingSegmentedControl, TabBar | SegmentedControl | | |
| `slider` | Slider | Slider | Slider | Slider | type=range | |
| `stepper` | Stepper, stepperStyle | | | | type=number, spinbutton | It takes a signal of any number, and has a `range` and a `step`. |
| `calendar` | DatePicker | DatePicker, rememberDatePickerState | showDatePicker, CalendarDatePicker | DateTimePicker | type=date | `time_picker` is for the time, and `wheel` for any values. |
| `calendar_view` | UICalendarView, decorationFor, MultiDatePicker | | TableCalendar, table_calendar, calendarBuilders, eventLoader | react-native-calendars, markedDates, markingType | FullCalendar, react-day-picker, heatmap | A month that shows something for each day: a ring, a disc, dots, a band or a price, by a `DayLook`. With `calendar(day).looks(…)` one of them is chosen. |
| `text_field` | TextField, textFieldStyle | TextField, OutlinedTextField, BasicTextField | TextField, TextFormField, InputDecoration | TextInput | input, type=text | It takes a `Signal<String>`, which has what is written at any time: `signal(String::new())`. |
| `number_field` | TextField(value:format:), NumberFormatter, FormatStyle | toIntOrNull | FilteringTextInputFormatter.digitsOnly, int.tryParse, NumberFormat | parseInt, parseFloat, NumericInput | type=number, inputmode=numeric, min, max | Its signal has a number, or an `Option` of one for a field that may be empty: `number_field(pages, 1..=9_999)`. It reads a comma, and tells what is not in the range by itself. |
| `multiline_text_field` | TextEditor | | maxLines: null | multiline | textarea | |
| `secure` | SecureField | PasswordVisualTransformation | obscureText | secureTextEntry | type=password, password | |
| `revealed` | SecureField toggle, eye button | VisualTransformation.None, passwordVisible, trailingIcon | obscureText toggle, suffixIcon, visibility_off | secureTextEntry toggle, eye icon, showPassword | show password, type=text toggle | `text_field(password).secure()` has an eye that does it. This is for a `text_input` of your own. |
| `error` | | isError, supportingText | errorText | | :invalid | |
| `form` | | | Form, FormState.validate, GlobalKey<FormState>, TextFormField validator | react-hook-form, Formik, yup | form, checkValidity | Each `text_field` has a `check`, and `form.check()` tells what is wrong and goes to the first field that is. |
| `Signal` | | onValueChange | onChanged | onChangeText, onChange | oninput, onchange | A field writes in its signal at each key, so what depends on it reads the signal. There is no handler for it. |
| `on_submit` | | KeyboardActions, onDone | onSubmitted, onFieldSubmitted, onEditingComplete | onSubmitEditing | onsubmit, submit | |
| `keyboard` | keyboardType, .numberPad, .decimalPad | KeyboardOptions, KeyboardType | TextInputType, keyboardType | keyboardType, inputMode | inputmode, type=number, type=email | |
| `return_key` | submitLabel | ImeAction, imeAction | textInputAction, TextInputAction | returnKeyType | enterkeyhint | |
| `capitalize` | textInputAutocapitalization | KeyboardCapitalization | textCapitalization | autoCapitalize | autocapitalize | |
| | | KeyboardCapitalization.Characters | | textTransform | text-transform, uppercase, capitalize | The words themselves are changed, with `to_uppercase` of Rust. |
| `focused` | @FocusState, FocusState | FocusRequester, requestFocus, LocalFocusManager | FocusNode, autofocus, FocusScope | ref.focus, autoFocus, onFocus | :focus, focus(), tabindex | A `Signal<bool>`: `set(true)` opens the keyboard. `on_blur` tells that the field was left. |
| `hide_keyboard` | resignFirstResponder, scrollDismissesKeyboard, endEditing | LocalSoftwareKeyboardController, clearFocus | unfocus | Keyboard.dismiss, keyboardDismissMode, keyboardShouldPersistTaps | blur() | |
| `search_field` | searchable, UISearchBar | SearchBar, DockedSearchBar | SearchDelegate, SearchAnchor | | type=search | A `text_field` with a magnifier and a button that clears it. |
| `spinner` | ProgressView | CircularProgressIndicator | CircularProgressIndicator, CupertinoActivityIndicator | ActivityIndicator | loader, loading | In a button, `busy(is_loading)` shows one. |
| `progress_bar` | | LinearProgressIndicator | LinearProgressIndicator | ProgressBar | progress, meter | From 0 to 1. |
| `card` | GroupBox, Form, Section, insetGrouped, listStyle | Card, ElevatedCard | Card, CupertinoListSection, CupertinoFormSection | | fieldset | Rows go to its edges, with a line between them: `card().child(list_row("Wi-Fi").switch(is_on))`. A name over it is a `caption`. |
| `list_row` | LabeledContent, HStack in List, role: .destructive | ListItem | ListTile | List.Item | | With `.switch(is_on)`, `.value(..)`, `.stepper(..)`, `.badge(..)`, `.chevron()` and `.danger()`. |
| `separator` | Divider, listRowSeparator | Divider, HorizontalDivider | Divider, VerticalDivider | ItemSeparatorComponent | hr, divide-y | A `card` draws the lines between its rows by itself. |
| `edge_to_edge` | listRowInsets | | | | full-bleed, negative margin | It takes an element over the padding of the column around it, as a photo at the top of a card that clips: `card().clip()`. |
| `badge` | badge | Badge, BadgedBox | Badge | tabBarBadge | badge | A count for what is new, which is not there at 0. `badge(3).on(icon_button(…))` puts it on a corner. |
| `avatar` | | | CircleAvatar | Avatar | avatar | The letters of a name, until there is an `image`. |
| | | Chip, AssistChip, FilterChip | Chip | | chip, tag, pill | It is a small `row` with a radius. |
| `empty_state` | ContentUnavailableView | | | ListEmptyComponent | empty state, placeholder | `loading_state` and `error_state` go with it: a `one_of` shows one of them or the list. |
| `animate` | withAnimation, easeInOut | animateFloatAsState, animateDpAsState, Animatable, tween | AnimationController, Tween, TweenAnimationBuilder, AnimatedBuilder, CurvedAnimation | Animated, Animated.timing, useSharedValue, withTiming, useAnimatedStyle | transition, animation-duration, ease-in-out | The time is in seconds, and not in milliseconds. |
| `spring` | .spring(), interpolatingSpring, bouncy | spring, SpringSpec | SpringSimulation, SpringDescription | withSpring, Animated.spring | | |
| `transition` | transition, AnyTransition, .move(edge:) | fadeIn, slideInVertically, EnterTransition | AnimatedSwitcher, SlideTransition, AnimatedCrossFade | entering, exiting, FadeIn | AnimatePresence, @starting-style | |
| `animate_layout` | animation(_:value:), contentTransition | animateContentSize, animateItem, LookaheadScope | AnimatedContainer, AnimatedSize, AnimatedPositioned, AnimatedList | LayoutAnimation, Layout animations, LinearTransition | view-transition | |
| `shared_element` | matchedGeometryEffect, matchedTransitionSource, @Namespace | SharedTransitionLayout, sharedElement, sharedBounds | Hero | sharedTransitionTag | view-transition-name | |
| `repeat` | repeatForever | rememberInfiniteTransition, infiniteRepeatable | | Animated.loop, withRepeat | @keyframes, animation, infinite | |
| `scale` | scaleEffect | | Transform.scale, ScaleTransition | | scale | |
| `rotation` | rotationEffect, .degrees | rotate, rotationZ | Transform.rotate, RotationTransition | rotate: '45deg' | rotate, deg, degrees | It is in radians, and not in degrees. |
| `Curve` | timingCurve | CubicBezierEasing, FastOutSlowInEasing | Curves, Cubic | Easing, Easing.bezier | cubic-bezier, transition-timing-function | |
| `spawn` | task, Task, async let | rememberCoroutineScope, launch, viewModelScope, produceState | FutureBuilder, StreamBuilder, async | async await, Promise, useQuery, Suspense | | A handler is no `async` function: it starts one. A future ends with the screen that started it. |
| `fetch` | URLSession, Alamofire | Retrofit, OkHttp, Ktor | http.get, Dio | axios, XMLHttpRequest | fetch | On Android the app asks for `android.permission.INTERNET` in `[package.metadata.aratu.android]`. |
| `is_online` | NWPathMonitor, Reachability | ConnectivityManager, registerDefaultNetworkCallback, NetworkCapabilities | connectivity_plus, Connectivity, checkConnectivity | NetInfo, useNetInfo, isConnected | navigator.onLine, online, offline | For what a screen says, and not to refuse a request: the system is wrong at times. |
| `wait_for_network` | waitsForConnectivity | NetworkType.CONNECTED, setRequiredNetworkType | | networkMode, NetInfo.addEventListener, onlineManager | background sync, SyncManager | `fetch(request).wait_for_network()` is sent once there is a network. |
| `query` | URLComponents, URLQueryItem | HttpUrl, Uri.Builder, appendQueryParameter | Uri.https, queryParameters | URLSearchParams | encodeURIComponent, query string | `encoded` is for the other parts of an address. |
| `file` | uploadTask(with:fromFile:) | MultipartBody, @Part, asRequestBody | MultipartRequest, MultipartFile, MultipartFile.fromPath | FormData, FileSystem.uploadAsync | multipart, enctype, upload | A request with a file, by its path or as bytes. The texts beside it are `part`. |
| `upload_progress` | didSendBodyData, fractionCompleted | ProgressRequestBody, CountingRequestBody | onSendProgress | onUploadProgress, uploadProgress | upload.onprogress, ProgressEvent | A signal from 0 to 1, as `progress_bar` takes it. |
| `background` | DispatchQueue.global, Task.detached, actor | Dispatchers.IO, withContext, Dispatchers.Default | compute, Isolate | worklet, Web Worker | | A signal stays on the thread of the app: it is set after the `await`, and not in the work. |
| `after` | DispatchQueue.main.asyncAfter, Task.sleep | delay, Handler.postDelayed | Future.delayed, Timer | setTimeout | setTimeout | In a test, `advance(0.3)` lets the time pass, and `settle` does not. |
| `sleep` | Timer.publish, TimelineView | | Timer.periodic | setInterval | setInterval, requestAnimationFrame | |
| `app_state` | scenePhase, applicationDidEnterBackground | LifecycleEventObserver, onPause | WidgetsBindingObserver, AppLifecycleState | AppState, AppState.addEventListener | visibilitychange, beforeunload | |
| `on_resume` | willEnterForeground, applicationWillEnterForeground | onResume, onRestart, LifecycleResumeEffect | didChangeAppLifecycleState | refetchOnWindowFocus | | |
| `on_link` | onOpenURL, deep link, universal link | intent-filter, onNewIntent, navDeepLink | app_links, uni_links | Linking.getInitialURL, Linking.addEventListener | | `links` in `[package.metadata.aratu]` has the schemes of the app. |
| `keep_awake` | isIdleTimerDisabled, beginActivity | keepScreenOn, FLAG_KEEP_SCREEN_ON, WakeLock | wakelock_plus, WakelockPlus.enable | useKeepAwake, expo-keep-awake, activateKeepAwakeAsync | navigator.wakeLock, wakeLock.request | Called as the screen is described, and it ends with that screen: there is nothing to turn off. |
| `open_url` | openURL, Link, UIApplication.shared.open | LocalUriHandler, Intent.ACTION_VIEW | url_launcher, launchUrl | Linking.openURL, Linking | window.open, target=_blank | |
| `share` | ShareLink, UIActivityViewController | Intent.ACTION_SEND, ShareCompat | share_plus, Share.share | Share, Share.share | navigator.share | |
| `request_review` | requestReview, SKStoreReviewController, AppStore.requestReview | ReviewManager, launchReviewFlow, In-App Review | in_app_review, InAppReview | expo-store-review, StoreReview.requestReview | | On Android it opens the page of the app in its store, so there it is for a tap. |
| `copy` | UIPasteboard | LocalClipboardManager, ClipboardManager | Clipboard, Clipboard.setData | Clipboard, expo-clipboard | navigator.clipboard | |
| `pick_photos` | PhotosPicker, UIImagePickerController, PHPickerViewController | PickVisualMedia, rememberLauncherForActivityResult | image_picker, ImagePicker | expo-image-picker, launchImageLibrary | type=file | |
| `pick_files` | fileImporter, UIDocumentPickerViewController | ACTION_OPEN_DOCUMENT, OpenDocument, OpenMultipleDocuments | file_picker, FilePicker.platform.pickFiles, file_selector | expo-document-picker, getDocumentAsync, react-native-document-picker | type=file, showOpenFilePicker | `pick_file` for one. What is picked is a copy in the cache directory. |
| `save_file` | fileExporter, FileDocument | ACTION_CREATE_DOCUMENT, CreateDocument | getSaveLocation, FilePicker.platform.saveFile | StorageAccessFramework, saveDocuments | showSaveFilePicker, download | The file is written first, for instance in `cache_directory()`. |
| `Camera` | AVCaptureSession, AVFoundation | CameraX, PreviewView | camera, CameraPreview | expo-camera, vision-camera | getUserMedia | |
| `Player` | AVPlayer, AVAudioPlayer, AVQueuePlayer | ExoPlayer, Media3, MediaPlayer | audioplayers, just_audio, AudioPlayer | expo-audio, expo-av, useAudioPlayer, react-native-track-player | audio element, HTMLAudioElement | Make it while the screen is described: it ends with it. `Player::empty()` above the `stack` goes on from screen to screen. |
| `video` | VideoPlayer, AVPlayerLayer, AVPlayerViewController | PlayerView, PlayerSurface, VideoView | video_player, VideoPlayerController, chewie | expo-video, react-native-video, VideoView, useVideoPlayer | video element, HTMLVideoElement, playsinline | It is the picture alone: the buttons over it are elements of yours. |
| `Sound` | AudioServicesPlaySystemSound, AVAudioEngine | SoundPool | soundpool, flame_audio | react-native-sound | AudioContext, Web Audio | For what is short: it is loaded ahead and heard at once. |
| `set_now_playing` | MPNowPlayingInfoCenter, MPRemoteCommandCenter, UIBackgroundModes | MediaSession, MediaSessionService, MediaStyle | audio_service, just_audio_background | setAudioModeAsync, staysActiveInBackground | navigator.mediaSession, MediaMetadata | A method of a `Player`. It needs `background-audio = true` under `[package.metadata.aratu]`. |
| `Notification` | UNUserNotificationCenter, UserNotifications, UNCalendarNotificationTrigger | NotificationManager, NotificationCompat, AlarmManager, WorkManager | flutter_local_notifications, zonedSchedule | expo-notifications, notifee, scheduleNotificationAsync | Notification API | `show_every` is a reminder that comes back on days of the week. |
| `Page` | WKWebView, SFSafariViewController | WebView | webview_flutter, WebViewWidget | WebView, react-native-webview | iframe | |
| `sign_in` | ASWebAuthenticationSession, SignInWithAppleButton | CredentialManager, Custom Tabs | flutter_web_auth | expo-auth-session, OAuth | | |
| `authenticate` | LAContext, evaluatePolicy, LocalAuthentication, Face ID, Touch ID | BiometricPrompt, setAllowedAuthenticators | local_auth, LocalAuthentication, biometricOnly | expo-local-authentication, authenticateAsync, react-native-biometrics, disableDeviceFallback | navigator.credentials, WebAuthn | The code of the phone counts too, unless it is `authenticate_without_code`. `aratu docs diary` is an app that locks itself. |
| `method` | biometryType, canEvaluatePolicy | BiometricManager, canAuthenticate | canCheckBiometrics, getAvailableBiometrics | hasHardwareAsync, isEnrolledAsync, supportedAuthenticationTypesAsync | | In `aratu::biometrics`. Android does not tell a face from a finger. |
| `native` | UIViewRepresentable, UIViewControllerRepresentable | AndroidView | PlatformView, UiKitView | requireNativeComponent, Native Modules | | |
| `given` | UIHostingController | ComposeUIViewController | add-to-app, FlutterViewController, FlutterActivity, FlutterEngineGroup | brownfield, RCTRootView, RCTReactNativeFactory, initialProperties | | For a screen in an app that exists: `aratu docs existing-app`. |
| `answer` | | setResult | MethodChannel | | | What a screen in an app that exists tells that app. |
| `words!` | NSLocalizedString, String(localized:), LocalizedStringKey, String Catalog, xcstrings, Localizable.strings | stringResource, pluralStringResource, strings.xml, R.string, getString | AppLocalizations, gen-l10n, arb, easy_localization | i18next, react-i18next, useTranslation, i18n-js, expo-localization | i18n, l10n, translation, react-intl, FormatJS, gettext, fluent | What the app says is in `src/words.rs`, each word in all languages, and one that lacks something does not compile: `aratu docs languages`. |
| `languages!` | CFBundleLocalizations | localeConfig, locales_config.xml | supportedLocales, localizationsDelegates | | navigator.language, Accept-Language | They are in `Cargo.toml`. The phone chooses one of them, and offers all in its settings. |
| `left` | leading, .leading, .trailing | start, paddingStart, absolutePadding | EdgeInsetsDirectional, AlignmentDirectional | marginStart, paddingStart, paddingEnd | inline-start, inline-end, margin-inline-start | There is no `leading` and no `start`: `left` is where a line begins, which is at the right in an app in Arabic. |
| `left_to_right` | layoutDirection, semanticContentAttribute, environment(\.layoutDirection) | LocalLayoutDirection, LayoutDirection.Rtl, supportsRtl | Directionality, TextDirection.rtl | I18nManager, forceRTL, isRTL, writingDirection | dir, dir="rtl", direction: rtl, rtl | An app whose language runs from right to left is mirrored by itself. This keeps an element, and all in it, as it is written. |
| `directional` | flipsForRightToLeftLayoutDirection | Icons.AutoMirrored, autoMirrored | matchTextDirection | | | For an icon of yours that points along a line. Those of `icons` that do have it. |
| `written` | DateFormatter, .formatted(), setLocalizedDateFormatFromTemplate | DateTimeFormatter, getBestDateTimePattern | DateFormat, intl | date-fns, dayjs, moment.js | Intl.DateTimeFormat, toLocaleDateString | It names the parts, `day.written("EEEE d MMMM")`, and the language of the user orders them: `aratu docs dates`. |
| `written_from_now` | RelativeDateTimeFormatter, Text(date, style: .relative) | DateUtils, getRelativeTimeSpanString | timeago | formatDistanceToNow, fromNow | Intl.RelativeTimeFormat, time ago | |
| `money` | NumberFormatter, currencyCode, .currency(code:) | getCurrencyInstance, NumberFormat | simpleCurrency, NumberFormat.currency | | Intl.NumberFormat, toLocaleString, toFixed | `number` and `percent` are for those without a currency. |
| `locale` | Locale.current | Locale.getDefault, LocalConfiguration.locales | Localizations.localeOf | getLocales | | The language of the app and the region of its user, with the names of months and days. |
| `local_time` | Date(), Calendar.current | LocalDateTime.now | DateTime.now | new Date(), Date.now | | |
| `Date` | Date, DateComponents, startOfDay | LocalDate, LocalTime | DateTime, TimeOfDay | dayjs, date-fns, moment, startOfDay | chrono, NaiveDate | A day with no time, and `Time` is one with no day. What reads `Date::today()` follows at midnight. |
| `Moment` | Date, ISO8601DateFormatter, TimeZone | Instant, OffsetDateTime, ZonedDateTime | DateTime.parse, toLocal | new Date, toISOString, moment, Date.parse | DateTime, Utc, Timestamp, SystemTime | What a server tells. `date` and `time` are what the clock of the user shows then. |
| | #if os(iOS) | Build.VERSION | Platform.isIOS, kIsWeb | Platform, Platform.OS, Platform.select | | Rust tells it: `cfg!(target_os = "ios")`. |
| `accessibility_label` | accessibilityLabel, accessibilityIdentifier | contentDescription, semantics, testTag | Semantics, semanticLabel | accessibilityLabel, testID | aria-label, alt, data-testid | Tests find elements by it: there are no other marks for them. |
| `accessibility_hidden` | accessibilityHidden | clearAndSetSemantics, invisibleToUser | ExcludeSemantics | accessibilityElementsHidden, importantForAccessibility | aria-hidden | |
| `announce` | UIAccessibility.post, AccessibilityNotification.Announcement | announceForAccessibility, liveRegion | SemanticsService.announce | AccessibilityInfo.announceForAccessibility, accessibilityLiveRegion | aria-live, role="status", role="alert" | A `toast` does it by itself. |
| `prefers_reduced_motion` | accessibilityReduceMotion, isReduceMotionEnabled, prefersCrossFadeTransitions | ANIMATOR_DURATION_SCALE, areAnimatorsEnabled, MotionDurationScale | MediaQuery.disableAnimations, disableAnimationsOf | AccessibilityInfo, isReduceMotionEnabled, useReducedMotion | prefers-reduced-motion, motion-reduce, motion-safe | Animations, transitions, screens and components follow it by themselves. It is for a `canvas` that is drawn on and on. |
| `essential` | | | AnimationBehavior.preserve | ReduceMotion.Never | | It has an animation or a `Transition` move also for who asked for less motion. |
| `prefers_bold_text` | legibilityWeight, isBoldTextEnabled | fontWeightAdjustment | MediaQuery.boldText, boldTextOf | isBoldTextEnabled | | Each text and icon is heavier already. |
| `prefers_more_contrast` | colorSchemeContrast, isDarkerSystemColorsEnabled | UiModeManager.getContrast | MediaQuery.highContrast | isDarkerSystemColorsEnabled, isHighTextContrastEnabled | prefers-contrast, forced-colors | The colors of `theme` follow it already: it is for those that are your own. |
| `prefers_reduced_transparency` | accessibilityReduceTransparency, isReduceTransparencyEnabled | | | isReduceTransparencyEnabled | prefers-reduced-transparency | A `material` is the `background` of its element then. |
| `is_screen_reader_on` | UIAccessibility.isVoiceOverRunning, accessibilityVoiceOverEnabled | isTouchExplorationEnabled, getRecommendedTimeoutMillis | MediaQuery.accessibleNavigation | AccessibilityInfo.isScreenReaderEnabled | | For what leaves by itself. |
| `Headless` | XCUIApplication, XCTest, ViewInspector, #Preview | composeTestRule, createComposeRule, Espresso, @Preview | WidgetTester, testWidgets, pumpWidget | @testing-library/react-native, Detox, Jest, render | Playwright, Cypress, Puppeteer | |
| `tap` | XCUIElement.tap | performClick | tester.tap | fireEvent.press, userEvent.press | page.click | |
| `settle` | waitForExistence, XCTestExpectation | waitForIdle, waitUntil | pumpAndSettle, pump | waitFor, act, findByText | waitForSelector | |
| `find` | | onNodeWithText, assertIsDisplayed, onNodeWithTag | find.text, findsOneWidget, find.byKey | getByText, queryByText, getByTestId, screen.debug | querySelector, locator | |
| `type_text` | typeText | performTextInput, performTextReplacement | enterText | fireEvent.changeText, userEvent.type | page.fill, page.type | It goes on after the text that the field has. |
| `assert_looks_like` | assertSnapshot, SnapshotTesting | Paparazzi, Roborazzi | matchesGoldenFile, golden | toMatchSnapshot, toMatchImageSnapshot | toHaveScreenshot | |
