Pod::Spec.new do |s|
  s.name = 'NotesScreen'
  s.version = '0.0.1'
  s.summary = 'The notes, a screen made with Aratu.'
  s.homepage = 'https://github.com/Salve-Software/aratu'
  s.license = 'MIT OR Apache-2.0'
  s.author = 'Aratu'
  s.source = { path: '.' }
  s.platforms = { ios: '16.0' }
  s.source_files = 'ios/*.{h,mm}'
  s.vendored_frameworks = 'ios/Notes.xcframework'
  install_modules_dependencies(s)
end
