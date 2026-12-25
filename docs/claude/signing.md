# Signing and Notarization of Dartel.app

The `package` job of `.github/workflows/release.yml` gives `Dartel.app` an
ad-hoc signature. On a version tag, and on a run started by hand from the
Actions tab, the `sign` job then looks for five secrets in the `release`
environment of the repository.

- With none of them, it does nothing, and the release gets the app with the
  ad-hoc signature.
- With all of them, it signs the app with the Developer ID certificate, sends
  it to the Apple notary service, staples the ticket to it, checks it with
  `spctl`, and puts it in the place of the package of the `package` job.
- With some of them, it fails and names the missing ones, and no release is
  created. A refused notarization fails the same way, with the log of Apple in
  the output of the job.

The certificate and the key reach only this job, which builds no crate.

Both jobs sign `Dartel.app/Contents/MacOS/dartel-start` before the app,
because signing the app gives a second executable in it no signature, and
Apple notarizes an app only when every executable in it has a Developer ID
signature and the hardened runtime.

## Secrets

| Secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE` | The Developer ID Application certificate and its private key as a `.p12` file, in Base64 |
| `APPLE_CERTIFICATE_PASSWORD` | The password of the `.p12` file |
| `APPLE_API_KEY` | The text of the `.p8` file of an App Store Connect API team key |
| `APPLE_API_KEY_ID` | The key ID of that key |
| `APPLE_API_ISSUER_ID` | The issuer ID above the list of team keys |

## Setup

The setup needs a membership in the Apple Developer Program and its Account
Holder role.

1. In Keychain Access, choose Certificate Assistant, then Request a
   Certificate From a Certificate Authority, and save the request to disk.
2. Under Certificates of the
   [developer account](https://developer.apple.com/account/resources), add a
   certificate of the type Developer ID Application with that request. Choose
   G2 Sub-CA as its intermediary, because the previous one expires on
   February 1, 2027. Download the certificate and open it, so that Keychain
   Access joins it with its private key.
3. In My Certificates of Keychain Access, export the certificate as a `.p12`
   file with a password.
4. In [App Store Connect](https://appstoreconnect.apple.com/), open Users and
   Access, then Integrations, request access to the App Store Connect API, and
   generate a team key with the Developer role. `notarytool` takes no
   individual key. The `.p8` file can be downloaded once.
5. Store the secrets. `gh` asks for the values that no file holds.

   ```sh
   base64 -i DeveloperID.p12 | gh secret set APPLE_CERTIFICATE --env release
   gh secret set APPLE_CERTIFICATE_PASSWORD --env release
   gh secret set APPLE_API_KEY --env release < AuthKey_KEYID.p8
   gh secret set APPLE_API_KEY_ID --env release
   gh secret set APPLE_API_ISSUER_ID --env release
   ```

6. Run the workflow by hand before the next version tag. It creates no
   release, and its `package-aarch64-apple-darwin` artifact is the signed app.

   ```sh
   gh workflow run release.yml
   ```

A certificate of the G2 authority is valid for one year. Repeat steps 1 to 3
and store the first two secrets again before it expires. The apps signed until
then keep working, because their signatures carry a timestamp of Apple.

## Entitlements

Apple notarizes only an app with the hardened runtime. macOS answers a request
of a program in a tab for the microphone, the camera, the location, the
contacts, the calendars, the photos, or the control of another app with Apple
Events by the signature of Dartel, and the hardened runtime needs an
entitlement for each of them. `crates/app/dartel/macos/Dartel.entitlements`
holds all seven, so a program in a tab gets the same answers from the signed
app as from the app with the ad-hoc signature, which has no hardened runtime.
macOS asks the user about Apple Events, and refuses the microphone, the
contacts, and the calendars with both signatures, because `Info.plist` holds no
usage description for them.
