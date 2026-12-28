# French glossary

The words `crates/gui/i18n/fr.toml` uses for the app's recurring terms, so every screen says the same thing. Drafted
from [GLOSSARY.md](../GLOSSARY.md) and `en.toml`; the style, the terms kept in English, On / Off, the
tray icon, "device", "calibrate" and "Pre-map" are decided; the rest is a proposal, open
to review. **A change here is a change everywhere
in `fr.toml`.** More English terms may stay English as the review goes.

## Style

- **vous**, short sentences, the English's tone.
- **French spaces**: a no-break space (U+00A0) before `:` `;` `?` `!` (egui never wraps there; it can wrap at the
  narrow U+202F, so not that one).
- **Quotes stay straight**: a button's name in a sentence is `"Allumer"`, as in English (no « »).
- No comma before « et » or « ou » (the app's own rule; French agrees).
- Keys follow the French keyboard: Échap, Suppr, Inser, Verr num, Impr écran, Début, Fin, Pg préc, Pg suiv, Maj,
  Verr maj, Ctrl, Alt, Alt Gr, Win, Entrée, Espace, Pause, Arrêt défil.

## Kept in English

| English | French | Note |
|---|---|---|
| SideStick, vJoy, HidHide, Windows, Star Citizen | same | names |
| **On / Off** (the states) | On / Off | the states stay; the buttons are French (below) |
| **hat** | hat (masc.: « le hat ») | |
| **preset** | preset (masc.: « le preset ») | |
| **deadzone** | deadzone (fem.: « la deadzone ») | center / end: deadzone centrale / de fin de course |
| LED | LED (fem.: « une LED », plural « les LED ») | |
| macro | macro (fem.) | |

## The app's things

| English | French |
|---|---|
| device | **contrôleur** |
| input / output | entrée / sortie |
| axis, axes / button | axe, axes / bouton |
| key (keyboard) / modifier | touche / modificateur |
| profile | profil |
| game, linked game / link | jeu, jeu associé / associer |
| mode / parent mode | mode / mode parent |
| stack (action stack) | pile (d'actions) (not kept English) |
| action / step | action / étape |
| zone | zone |
| merge (two axes) | fusion, fusionner |
| split / part | scinder / partie |
| condition / shared condition | condition / condition partagée |
| curve / response curve | courbe / courbe de réponse |
| center band | bande centrale |
| output limit | limite de sortie |
| smoothing | lissage |
| toggle | bascule |
| pulse | impulsion |
| short / long press; press / release | appui court / long; appuyer / relâcher |
| wait (macro) | attente |
| rest, at rest / center | repos, au repos / centre |
| calibrate, calibration | **calibrer, calibration** |
| set up (a device) / setup | configurer / configuration |
| health / spike / drift | santé / pic / dérive |
| Hold inputs | Figer les entrées |
| live output | sortie en direct |
| Pre-map | **Pré-assignation**; to pre-map: pré-assigner |
| mapping, mapped | assignation, assigné |
| helper (program) / known programs | programme annexe / programmes connus |
| Ignore this device | Ignorer ce contrôleur |
| cog menu | menu ⚙ (« le menu de la roue dentée » in a sentence) |

## The app's states and places

| English | French |
|---|---|
| Switch on / Switch off | Allumer / Éteindre (the states stay On / Off) |
| tray icon ({tray_icon}) | **icône de la zone de notification**, used as « l'{tray_icon} » |
| tray | zone de notification |
| the doctor (Valentino) / checkup | le docteur (Valentino) / bilan |
| notification | notification |
| settings | réglages |
| Fix / Review (badges) | Corriger / Vérifier |
| Continue / Cancel / Done / Close | Continuer / Annuler / Terminé / Fermer |
