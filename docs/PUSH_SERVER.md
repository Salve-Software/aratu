# Notifications from your server

An iPhone keeps one connection to Apple, and an Android phone one to Google. A server gives a message to
the one that knows the phone, and that one brings it, also to an app that is closed. What the app does is
in `aratu docs push`. This is what the two ask for, and what the server sends.

`aratu push` tries the app before there is any of it. It gives the app on a simulator or an emulator what
its server would send:

```sh
aratu push "Ana" --body "On my way" --link my-chat://chats/7 --data chat=7
```

`--badge 3` sets the number on the icon of an iPhone. On an emulator the app has to be the one that `aratu run`
opened.

## 1. What the phones ask for

**Apple** wants a key, and the right to it for the app, from a developer account:

- A key for the "Apple Push Notifications service", made once at
  [developer.apple.com](https://developer.apple.com/account/resources/keys/list). It is a `.p8` file, and
  goes to the server with its Key ID and the Team ID.
- "Push Notifications" turned on for the identifier of the app, and a new provisioning profile after that.
  The tool puts the entitlement in the app, and says so if the profile does not allow it.

A simulator gets a token, too, with no account.

**Google** wants a project of Firebase, which costs nothing:

- An app with your `identifier` for Android, in the [console](https://console.firebase.google.com). It gives
  a `google-services.json`, which is no secret:

  ```toml
  [package.metadata.aratu.android]
  google-services = "google-services.json"
  ```

- The key of a service account, for the server. That one is a secret.

A phone without Google Play services, as some in China, gets no token.

## 2. What the app gives to the server

`token()` is an address, and who it is for. As JSON it is
`{"service":"apple-sandbox","value":"80f30a…"}`:

| `service`       | Who takes the message                        | When                                        |
| --------------- | -------------------------------------------- | ------------------------------------------- |
| `apple`         | `https://api.push.apple.com`                 | from the App Store or TestFlight            |
| `apple-sandbox` | `https://api.sandbox.push.apple.com`         | on a simulator, or signed for development   |
| `firebase`      | `https://fcm.googleapis.com`                 | on Android                                  |

Keep both, one for each phone of a user. The app sends it again at each start, and when it changes.

## 3. What the server sends

To an iPhone, over HTTP/2:

```sh
curl --http2 https://api.push.apple.com/3/device/80f30a… \
  -H "authorization: bearer $JWT" \
  -H "apns-topic: com.example.my-chat" \
  -H "apns-push-type: alert" \
  -H "apns-collapse-id: chat-7" \
  -d '{"aps":{"alert":{"title":"Ana","body":"On my way"},"sound":"default","badge":3},"link":"my-chat://chats/7","chat":"7"}'
```

`$JWT` is a JSON web token signed with the key, by ES256, with `kid` in its header and `iss`, the Team ID,
and `iat` in it. It is good for an hour, and Apple wants the same one for at least 20 minutes.

To an Android phone:

```sh
curl https://fcm.googleapis.com/v1/projects/my-chat-12345/messages:send \
  -H "authorization: Bearer $(gcloud auth print-access-token)" \
  -H "content-type: application/json" \
  -d '{"message":{"fid":"cUxNq2…","notification":{"title":"Ana","body":"On my way"},"data":{"link":"my-chat://chats/7","chat":"7"},"android":{"notification":{"tag":"chat-7"}}}}'
```

An older library of Firebase has no `fid`. Its `token` takes the value too.

- `link` is what the app is opened with when the user taps, as by any link. It is in the same place on both:
  beside `aps`, and in `data`.
- What else is there gets to the app as `message.data`, as texts.
- `apns-collapse-id` and `tag` are the name of the notification. A second one with the same name takes the
  place of the first, and `cancel("chat-7")`, of `notifications`, takes it away once the chat was read.
- Without a `title` and a `body` it is only for the app. To Apple that is
  `{"aps":{"content-available":1},"chat":"7"}`, with `apns-push-type: background` and `apns-priority: 5`, and
  no more than two or three in an hour. To Google it is one with `data` and no `notification`. The app hears of it
  by `on_message` while it is in sight, and works for it unseen with the feature `refresh`: `aratu docs refresh`.
- An Android phone that sleeps gets a message with `"android":{"priority":"high"}` at once, and any other when it
  wakes. That is for what its user then sees: Google lowers it for an app that shows nothing.
- All of it together has at most 4 KB.

## 4. When a phone is gone

Somebody deletes the app, or gets another phone. Take the token out when the answer is

- 410 (`Unregistered` or `ExpiredToken`) from Apple,
- 404 (`UNREGISTERED`) from Google.

`BadDeviceToken` from Apple is mostly one of `apple-sandbox` that was sent to `apple`, or the other way.
