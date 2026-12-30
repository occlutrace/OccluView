## OccluView German catalog.
## Keys, attributes and variables must match en.ftl exactly.

app-window-title = OccluView 3D Viewer
align-panel-title = Scans ausrichten
meshedit-window-title = Netzbearbeitung

settings-language-label = Sprache
settings-language-auto = Systemsprache
settings-language-auto-current = Systemsprache — { $language }
settings-language-catalog-fallback = { $tag } ist nicht verfügbar; Englisch wird verwendet.
settings-language-save-error = Spracheinstellung konnte nicht gespeichert werden. Neuer Versuch…

about-title = Über OccluView
about-tagline = Betrachter für Dentalscans
about-version = Version { $version }

update-window-title = OccluView aktualisieren
update-available-title = Update verfügbar
update-available-body = Version { $version } verfügbar
update-current-version = Installiert ist { $version }.
update-download = Update herunterladen
update-open-release = Release-Seite öffnen
update-later = Später
update-skip = Diese Version überspringen
update-skip-tooltip = Diese Version nicht mehr anbieten; das nächste Release wird angeboten
update-downloading = OccluView { $version } wird heruntergeladen
update-ready-title = OccluView { $version } bereit
update-ready-hint-windows =
    OccluView schließt zum Aktualisieren.
    Installer verifiziert. OccluView schließt, während Windows das Update anwendet.
update-ready-hint-other =
    Das Installationsprogramm öffnet sich.
    Paket verifiziert. Der System-Installer öffnet sich — Update dort bestätigen.
update-install-close = Installieren und schließen
update-save-first =
    Zuerst Änderungen speichern.
    Änderungen speichern und das aktive Werkzeug vor der Installation beenden.
update-failed-title = Update fehlgeschlagen
update-dismiss = Schließen

error-open-title = Datei kann nicht geöffnet werden
error-add-title = Datei kann nicht hinzugefügt werden

## Help surface. Mouse buttons keep LMB/RMB/MMB. Key names use this catalog's spelling.

help-title = Tastatur- und Maussteuerung
help-close = Schließen
help-gesture-rmb-drag = RMB ziehen
help-gesture-mmb-drag = MMB ziehen
help-gesture-wheel-pinch = Rad / Pinch
help-gesture-mmb-click = MMB klicken
help-gesture-mmb-scene-tab = MMB: Szenenreiter
help-gesture-open = Strg/Command+O
help-gesture-undo = Strg/Command+Z
help-gesture-redo = Strg/Command+Y / Strg/Command+Shift+Z
help-gesture-delete = Entf

help-basic-tools = Bearbeiten / Ausrichten / Schnittansicht
help-basic-sculpt = Hinzufügen/Entfernen / Glätten
help-basic-close-scene = Szene über ihren Reiter oder Titel schließen
workspace-middle-close-hint = Mittelklick schließt die Szene
help-section-navigation = Navigation
help-section-tools = Werkzeuge
help-section-mesh-editing = Netzbearbeitung
help-section-sculpt = Sculpting
help-section-align-measure = Ausrichtung und Messung
help-section-cut-view = Schnittansicht
help-section-layers-preview = Ebenen und Explorer-Vorschau

help-hintline-navigation = RMB drehen · MMB schwenken · Rad/Pinch zoomt · MMB Fokus
help-hintline-navigation-macos-pan = RMB drehen · MMB schwenken · Trackpad-Scroll schwenkt · Rad/Pinch zoomt · MMB Fokus
help-hintline-navigation-macos-zoom = RMB drehen · MMB schwenken · Trackpad-Scroll zoomt · Rad/Pinch zoomt · MMB Fokus
help-hintline-mesh-editing = LMB Auswahl · Shift+Klick abwählen · Rechteck · Strg+Z rückgängig
help-hintline-sculpt = LMB sculpten · Shift wechselt Modus · Shift+Rad Größe · Strg+Rad Stärke
help-hintline-align = LMB Punkt · Strg/⌘+Ziehen drehen · Shift+Ziehen löschen · RMB rückgängig
help-hintline-cut = LMB setzen/verschieben · Strg+Rad im Schnitt skaliert · F spiegelt · Esc schließt
help-hintline-measure = LMB messen · RMB löscht · Rad Zoom · Esc schließt

help-hint-navigation-orbit-the-camera = Kamera drehen
help-hint-navigation-pan-the-camera = Kamera schwenken
help-hint-navigation-pan-the-camera-2 = Kamera schwenken
help-hint-navigation-zoom-toward-the-pointer = Zum Zeiger zoomen
help-hint-navigation-recenter-on-the-surface = Auf Oberfläche zentrieren
help-hint-navigation-recenter-on-the-surface-when-enabled = Auf Oberfläche zentrieren, wenn aktiviert
help-hint-navigation-open-the-layer-or-scene-menu-when-stationary = Ebenen- oder Szenenmenü durch Klicken ohne Ziehen öffnen
help-hint-tools-open-a-file = Datei öffnen
help-hint-tools-open-cut-view = Schnittansicht öffnen
help-hint-tools-arm-the-ruler = Lineal aktivieren
help-hint-tools-arm-thickness = Dicke aktivieren
help-hint-tools-open-align = Ausrichtung öffnen
help-hint-tools-open-mesh-editing = Netzbearbeitung öffnen
help-hint-mesh-editing-select-a-face = Fläche auswählen
help-hint-mesh-editing-unmark-a-face-or-screen-selection = Flächen- oder Bildschirmauswahl aufheben
help-hint-mesh-editing-select-faces-in-a-screen-rectangle = Flächen im Bildschirmrechteck auswählen
help-hint-mesh-editing-draw-a-freehand-selection-outline = Freihand-Auswahlkontur zeichnen
help-hint-mesh-editing-close-and-apply-a-lasso-outline = Lasso schließen und anwenden
help-hint-mesh-editing-cancel-the-active-lasso-outline = Aktives Lasso abbrechen
help-hint-mesh-editing-select-all-visible-faces = Alle sichtbaren Flächen auswählen
help-hint-mesh-editing-delete-selected-faces = Ausgewählte Flächen löschen
help-hint-mesh-editing-undo-the-last-mesh-edit = Letzte Netzbearbeitung rückgängig
help-hint-mesh-editing-redo-the-last-mesh-edit = Letzte Netzbearbeitung wiederholen
help-hint-sculpt-choose-add-remove = Hinzufügen/Entfernen wählen
help-hint-sculpt-choose-smooth = Glätten wählen
help-hint-sculpt-sculpt-under-the-brush = Unter dem Pinsel sculpten
help-hint-sculpt-remove-or-strengthen-the-active-brush-mode = Aktiven Pinselmodus entfernen oder verstärken
help-hint-sculpt-gentle-relax = Strg/⌘+Shift beim Ziehen glättet sanft kleine Oberflächendetails.
help-hint-sculpt-change-brush-size = Pinselgröße ändern
help-hint-sculpt-change-brush-intensity = Pinselstärke ändern
help-hint-align-measure-place-an-alignment-point-or-measurement-point = Ausrichtungs- oder Messpunkt setzen
help-hint-align-measure-end-a-ruler-on-a-ruler-line = Nach dem ersten Punkt das Lineal auf einer Messlinie beenden; dieses Ende lässt sich entlang der Linie ziehen
help-hint-align-measure-switch-between-any-angle-and-90 = Zwischen beliebigem Winkel und 90° zur Linie wechseln
help-hint-align-measure-rotate-a-scan-in-align-s-manual-mode = Scan im manuellen Modus drehen
help-hint-align-measure-erase-an-align-exclusion-region = Ausschlussbereich löschen
help-hint-align-measure-change-align-exclusion-brush-size = Ausschlusspinselgröße ändern
help-hint-align-measure-undo-the-last-alignment-point-when-stationary = Letzten Ausrichtungspunkt durch Klicken ohne Ziehen rückgängig machen
help-hint-align-measure-clear-measurements-when-stationary = Messungen durch Klicken ohne Ziehen löschen
help-hint-align-measure-close-the-active-measurement-tool = Aktives Messwerkzeug schließen
help-hint-cut-view-plant-or-move-the-cut-disc = Schnittscheibe setzen oder verschieben
help-hint-cut-view-change-disc-size = Scheibengröße ändern
help-hint-cut-view-zoom-the-section-view = Schnittansicht zoomen
help-hint-cut-view-flip-the-kept-half-while-planted = Behaltene Hälfte spiegeln
help-hint-cut-view-unplant-the-disc-or-close-cut-view = Scheibe entfernen oder Schnitt schließen
help-hint-layers-preview-hide-the-layer-under-the-pointer = Ebene unter dem Zeiger ausblenden
help-hint-layers-preview-restore-the-last-hidden-layer = Zuletzt ausgeblendete Ebene einblenden
help-hint-layers-preview-toggle-layer-translucency = Ebenentransparenz umschalten
help-hint-layers-preview-orbit-the-preview-model = Vorschaumodell drehen
help-hint-layers-preview-zoom-the-preview-model = Vorschaumodell zoomen
help-hint-layers-preview-frame-the-preview-model = Vorschaumodell einpassen
help-hint-layers-preview-toggle-preview-wireframe = Vorschau-Drahtgitter umschalten

## Toolbar, empty state.

toolbar-open-label = Öffnen
toolbar-open-hint = 3D-Dateien öffnen ({ $shortcut })
dialog-filter-3d-files = 3D-Dateien
toolbar-recent-hint = Zuletzt verwendet
toolbar-add-label = Hinzufügen
toolbar-add-hint = Weitere Dateien zur Szene hinzufügen
toolbar-cut-label = Schnittansicht
toolbar-cut-hint = Modell entlang einer Ebene schneiden ({ $shortcut })
toolbar-cut-unavailable = Schnittansicht braucht eine sichtbare Ebene
cut-blocked-by-edit = Netzbearbeitung zuerst abschließen, dann Schnittansicht öffnen
toolbar-ruler-label = Lineal
toolbar-ruler-hint = Abstand messen: zwei Punkte auf dem Modell ({ $shortcut })
toolbar-thickness-label = Dicke
toolbar-thickness-hint = Wandstärke prüfen: Punkt auf der Schale ({ $shortcut })
toolbar-measure-needs-layer = Messung braucht eine sichtbare Netzebene
toolbar-align-label = Ausrichtung
toolbar-align-hint = Zwei Scans zusammenführen: je ein Punkt ({ $shortcut })
toolbar-edit-label = Bearbeiten
toolbar-edit-open = Netzbearbeitung ist offen
toolbar-edit-hint = Netzbearbeitung: Auswahl und Sculpting ({ $shortcut })
toolbar-settings-label = Einstellungen
toolbar-settings-hint = Einstellungen öffnen

empty-open-file = 3D-Datei öffnen
empty-formats-hint = STL · PLY · OBJ · GLB · OFF — oder Dateien hierher ziehen

## Loading and export.

load-queued = { $count ->
    [one] { $count } Ebene in Warteschlange
   *[other] { $count } Ebenen in Warteschlange
}
load-opening = { $count ->
    [one] { $count } Datei wird geöffnet…
   *[other] { $count } Dateien werden geöffnet…
}
load-adding = { $count ->
    [one] { $count } Datei wird hinzugefügt…
   *[other] { $count } Dateien werden hinzugefügt…
}
load-open-failed-start = Öffnen fehlgeschlagen: Loader startet nicht
load-add-failed-start = Hinzufügen fehlgeschlagen: Loader startet nicht
load-loader-failed-summary = Szenen-Loader konnte nicht gestartet werden.
load-file-too-large = Die Datei ist { $size } GiB groß — mehr als die { $limit } GiB, die das Programm am Stück liest
load-memory-budget-exceeded = Die aktuelle Szene und diese Dateien benötigen etwa { $size } GiB; das Importlimit beträgt { $limit } GiB. Ebenen schließen oder weniger Dateien laden.
load-memory-needs-larger-computer = Zum Öffnen werden etwa { $size } GiB Arbeitsspeicher benötigt; auf diesem Computer stehen dem Viewer { $limit } GiB zur Verfügung. Ein Computer mit mindestens { $memory } GB Arbeitsspeicher kann es öffnen. Oder Ebenen schließen und weniger Dateien laden.
load-action-failed-open = Öffnen fehlgeschlagen: { $detail }
load-action-failed-add = Hinzufügen fehlgeschlagen: { $detail }
load-superseded-parked-open = Eine neuere Datei wartet: zuerst deren Abfrage beantworten

export-nothing-visible = Nichts Sichtbares zu speichern
export-unsupported-format = Nicht unterstütztes Format
export-scene-saved = Szene gespeichert: { $path }
export-scene-saved-unmerged = Szene gespeichert (Texturen nicht zusammengeführt): { $path }
export-scene-failed-title = Szene konnte nicht gespeichert werden
export-scene-failed-summary = Szene konnte nicht gespeichert werden: { $detail }
export-layers-saved = { $written ->
    [one] { $written } Ebene nach { $dir } gespeichert
   *[other] { $written } Ebenen nach { $dir } gespeichert
}
export-layers-saved-failed = { $written ->
    [one] { $written } Ebene nach { $dir } gespeichert
   *[other] { $written } Ebenen nach { $dir } gespeichert
}; { $failed ->
    [one] { $failed } konnte nicht geschrieben werden
   *[other] { $failed } konnten nicht geschrieben werden
}
export-layers-saved-renamed = { $written ->
    [one] { $written } Ebene nach { $dir } gespeichert
   *[other] { $written } Ebenen nach { $dir } gespeichert
}; { $renamed ->
    [one] { $renamed } Datei umbenannt, um Bestehendes zu erhalten
   *[other] { $renamed } Dateien umbenannt, um Bestehendes zu erhalten
}
export-layers-saved-failed-renamed = { $written ->
    [one] { $written } Ebene nach { $dir } gespeichert
   *[other] { $written } Ebenen nach { $dir } gespeichert
}; { $failed ->
    [one] { $failed } konnte nicht geschrieben werden
   *[other] { $failed } konnten nicht geschrieben werden
}; { $renamed ->
    [one] { $renamed } Datei umbenannt, um Bestehendes zu erhalten
   *[other] { $renamed } Dateien umbenannt, um Bestehendes zu erhalten
}
mesh-exported-aligned = { $name } in ausgerichteter Position als { $format } exportiert: { $path }
mesh-exported-aligned-warnings = { $name } in ausgerichteter Position als { $format } exportiert (Warnungen: { $warnings }): { $path }
mesh-exported-unmoved = { $name } exportiert (Scan wurde nicht bewegt) als { $format }: { $path }
mesh-exported-unmoved-warnings = { $name } exportiert (Scan wurde nicht bewegt) als { $format } (Warnungen: { $warnings }): { $path }
mesh-warning-vertex-colors = Vertexfarben nicht geschrieben
mesh-warning-uvs = UVs nicht geschrieben
mesh-warning-texture-image = Texturbild nicht geschrieben
mesh-warning-vertex-alpha = Vertex-Alpha wurde nicht geschrieben
mesh-export-warnings = Exportwarnungen: { $warnings }
mesh-export-failed-title = Ebene konnte nicht exportiert werden
mesh-export-failed-summary = Ebene konnte nicht exportiert werden: { $detail }

## Repair card and toasts.

repair-title = Netzreparatur
repair-clean-headline = Nichts zu reparieren — Netz ist sauber
repair-line-welded = { $count ->
    [one] { $grouped } doppelten Vertex verschweißt
   *[other] { $grouped } doppelte Vertices verschweißt
}
repair-line-slivers = { $count ->
    [one] { $grouped } Sliver-Fläche entfernt
   *[other] { $grouped } Sliver-Flächen entfernt
}
repair-line-duplicate-faces = { $count ->
    [one] { $grouped } doppelte Fläche entfernt
   *[other] { $grouped } doppelte Flächen entfernt
}
repair-line-nonmanifold = { $count ->
    [one] { $grouped } nicht-mannigfaltige Kante repariert
   *[other] { $grouped } nicht-mannigfaltige Kanten repariert
}
repair-line-bowtie = { $count ->
    [one] { $grouped } Bowtie-Vertex getrennt
   *[other] { $grouped } Bowtie-Vertices getrennt
}
repair-line-reoriented = { $count ->
    [one] { $grouped } Dreieck neu orientiert
   *[other] { $grouped } Dreiecke neu orientiert
}
repair-line-flipped = { $count ->
    [one] { $grouped } umgekrempeltes Teil gewendet
   *[other] { $grouped } umgekrempelte Teile gewendet
}
repair-line-debris = { $count ->
    [one] { $grouped } Trümmerteil entfernt
   *[other] { $grouped } Trümmerteile entfernt
}
repair-line-pinholes = { $count ->
    [one] { $grouped } Pinhole geschlossen
   *[other] { $grouped } Pinholes geschlossen
}
repair-line-unused = { $count ->
    [one] { $grouped } ungenutzten Vertex entfernt
   *[other] { $grouped } ungenutzte Vertices entfernt
}
repair-open-rims = { $count ->
    [one] { $grouped } offener Rand (Scangrenze)
   *[other] { $grouped } offene Ränder (Scangrenze)
}
repair-skipped-rims = { $count ->
    [one] { $grouped } Rand nicht gefüllt (nicht einfach)
   *[other] { $grouped } Ränder nicht gefüllt (nicht einfach)
}
repair-copy-title = Reparaturbericht — { $layer }
repair-copy-before = Vorher: { $vertices } Vertices, { $triangles } Dreiecke
repair-copy-after = Nachher: { $vertices } Vertices, { $triangles } Dreiecke
repair-copy-welded = Doppelte Vertices verschweißt
repair-copy-slivers = Sliver-Flächen entfernt
repair-copy-duplicate-faces = Doppelte Flächen entfernt
repair-copy-nonmanifold = Nicht-mannigfaltige Kanten repariert
repair-copy-bowtie = Bowtie-Vertices getrennt
repair-copy-reoriented = Dreiecke neu orientiert
repair-copy-flipped = Umgekrempelte Teile gewendet
repair-copy-debris = Trümmerteile entfernt
repair-copy-debris-faces = Trümmerflächen entfernt
repair-copy-pinholes = Pinholes geschlossen
repair-copy-unused = Ungenutzte Vertices entfernt
repair-copy-open-rims = Offene Ränder übrig (Scangrenze)
repair-copy-skipped-rims = Ränder übersprungen (nicht einfach)
repair-toast-welded = { $count ->
    [one] { $count } Vertex verschweißt
   *[other] { $count } Vertices verschweißt
}
repair-toast-slivers = { $count ->
    [one] { $count } Sliver entfernt
   *[other] { $count } Sliver entfernt
}
repair-toast-duplicate-faces = { $count ->
    [one] { $count } doppelte Fläche
   *[other] { $count } doppelte Flächen
}
repair-toast-nonmanifold = { $count ->
    [one] { $count } nicht-mannigfaltige Kante repariert
   *[other] { $count } nicht-mannigfaltige Kanten repariert
}
repair-toast-bowtie = { $count ->
    [one] { $count } Bowtie getrennt
   *[other] { $count } Bowties getrennt
}
repair-toast-reoriented = { $count ->
    [one] { $count } Dreieck neu orientiert
   *[other] { $count } Dreiecke neu orientiert
}
repair-toast-flipped = { $count ->
    [one] { $count } Teil gewendet
   *[other] { $count } Teile gewendet
}
repair-toast-debris = { $count ->
    [one] { $count } Trümmerteil verworfen
   *[other] { $count } Trümmerteile verworfen
}
repair-toast-pinholes = { $count ->
    [one] { $count } Pinhole geschlossen
   *[other] { $count } Pinholes geschlossen
}
repair-toast-unused = { $count ->
    [one] { $count } Vertex entfernt
   *[other] { $count } Vertices entfernt
}
repair-toast-skipped = { $count ->
    [one] { $count } Rand übersprungen (nicht einfach)
   *[other] { $count } Ränder übersprungen (nicht einfach)
}
repair-toast-done = Repariert { $layer }: { $parts }
repair-toast-clean-rims = Netz bereits sauber: { $layer }, { $count ->
    [one] { $count } offener Rand
   *[other] { $count } offene Ränder
}
repair-toast-clean = Netz bereits sauber: { $layer }
repair-edit-busy = Ebenenbearbeitung läuft bereits
repair-units-unconfirmed = Die Einheiten von { $layer } sind nicht bestätigt, daher ist die Größe unbekannt. Im Menü dieser Ebene Millimeter oder Meter bestätigen und erneut reparieren
repair-edit-failed-title = Ebene konnte nicht bearbeitet werden
repair-edit-failed-summary = Ebene konnte nicht bearbeitet werden: { $detail }
edit-locked-status = { $status } (nicht rückgängig: Snapshot zu groß)

## Layers overlay, layer menu, scene menu.

layers-title = Ebenen
layers-count = { $count ->
    [one] { $count } Ebene
   *[other] { $count } Ebenen
}
layers-row-hide = Ebene ausblenden
layers-row-show = Ebene einblenden
layers-row-opacity = Ebenendeckkraft
layers-row-remove = Ebene entfernen

layer-menu-next-tint = Nächste Tönung
layer-menu-hide-colors = Scanfarben ausblenden
layer-menu-show-colors = Scanfarben anzeigen
layer-menu-disable-texture = Textur deaktivieren
layer-menu-show-texture = Textur anzeigen
layer-menu-mesh-editing = Netzbearbeitung
layer-menu-split-bridge = Brücke trennen…
layer-menu-repair = Netzreparatur
layer-menu-flip-normals = Normalen umkehren
layer-menu-export = Ebene exportieren…
layer-menu-hide-wireframe = Drahtgitter ausblenden
layer-menu-show-wireframe = Drahtgitter-Overlay
layer-menu-remove = Ebene entfernen

scene-menu-title = Szene
scene-menu-save = Szene speichern unter…
scene-menu-save-each = Jede Ebene speichern…
scene-menu-reset = Positionen zurücksetzen
scene-menu-fit = Ansicht einpassen

## Mesh editor palette.

meshedit-tab-edit = Netzbearbeitung
meshedit-tab-sculpt = Sculpting
meshedit-cancel-session = Sitzung abbrechen (Änderungen werden verworfen)
meshedit-section-selection = Auswahl
meshedit-section-edit-selection = Auswahl bearbeiten
meshedit-section-close-holes = Löcher schließen
meshedit-section-sculpt = Sculpting
meshedit-cell-lasso = Lasso
meshedit-cell-lasso-hint = Freihandkontur: Klick setzt Punkte, Doppelklick schließt · Shift hebt auf
meshedit-cell-object = Objekt
meshedit-cell-object-hint = Ganzes Objekt eines mehrteiligen STL anklicken · Shift hebt auf
meshedit-cell-surface = Oberfläche
meshedit-cell-surface-hint = Nur sichtbare Vorderseite markieren
meshedit-cell-through = Durchgehend
meshedit-cell-through-hint = Durch das Netz markieren, inkl. verdeckter Seiten
meshedit-cell-all = Alle
meshedit-cell-all-hint = Alle Flächen markieren (Strg+A)
meshedit-cell-none = Keine
meshedit-cell-none-hint = Markierung löschen
meshedit-cell-invert = Umkehren
meshedit-cell-invert-hint = Markierte und unmarkierte Flächen tauschen
meshedit-cell-delete = Löschen
meshedit-cell-delete-hint = Markierte Flächen löschen
meshedit-cell-crop = Zuschneiden
meshedit-cell-crop-hint = Nur markierten Bereich behalten, Rest entfernen
meshedit-cell-cut = Ausschneiden
meshedit-cell-cut-hint = Markierte Flächen in neues Netz verschieben — Original bleibt
meshedit-cell-separate = Trennen
meshedit-cell-separate-hint = Markierten Bereich pro Zusammenhangskomponente trennen
meshedit-cell-close-holes = Löcher schließen
meshedit-cell-close-holes-hint = Löcher nur schließen, wenn umliegende Flächen gewählt sind. Scangrenzen bleiben offen.
meshedit-sculpt-addremove = Hinzufügen / Entfernen
meshedit-sculpt-addremove-hint = Material per Ziehen aufbauen; Shift trägt ab. Strg/⌘+Shift ebnet kleine Oberflächendetails. Shift+Rad skaliert, Strg+Rad ändert Stärke. Taste: 1.
meshedit-sculpt-smooth = Glätten
meshedit-sculpt-smooth-hint = Oberfläche per Ziehen entspannen; Shift verstärkt die Glättung. Shift+Rad skaliert, Strg+Rad ändert Stärke. Taste: 2.
meshedit-section-sculpt-tip = Spitze
meshedit-sculpt-tip-ball = Kugel
meshedit-sculpt-tip-ball-hint = Runde Auflage: in der Mitte am stärksten, zum Rand hin abfallend.
meshedit-sculpt-tip-knife = Messer
meshedit-sculpt-tip-knife-hint = Schmale Klinge, die quer zur Strichrichtung breiter wird.
meshedit-sculpt-tip-cylinder = Zylinder
meshedit-sculpt-tip-cylinder-hint = Flache Auflage mit weichem Rand zum Einebnen einer Fläche.

meshedit-slider-size = Größe
meshedit-slider-size-hint = Pinselgröße (Shift + Mausrad)
meshedit-slider-force = Stärke
meshedit-slider-force-hint = Pinselstärke (Strg + Mausrad)
meshedit-limit-value = Maximaler Umfang
meshedit-limit-label = Limit
meshedit-limit-checkbox-hint = Reparatur auf Ränder bis zu diesem Umfang beschränken
meshedit-limit-drag-hint = Aus schließt alle sicheren Löcher im Bereich; Scangrenze bleibt offen
meshedit-status-unsaved = Ungespeicherte Änderungen
meshedit-status-unsaved-hint = Offene Änderungen: Fertig übernimmt, Abbrechen verwirft
meshedit-status-hint-sculpt = Auf der Oberfläche ziehen zum Sculpten · RMB dreht
meshedit-status-hint-object = Objekt anklicken für Gesamtauswahl · Shift hebt auf
meshedit-status-hint-lasso = Klick umreißt · Doppelklick schließt · Shift hebt auf
meshedit-status-hint-default = Kasten ziehen zum Markieren · Shift abwählen · Entf löscht
meshedit-session-undo = Zurück
meshedit-session-undo-hint = Letzte Netzbearbeitung rückgängig (Strg+Z)
meshedit-session-redo = Wiederholen
meshedit-session-redo-hint = Rückgängig gemachte Netzbearbeitung wiederholen (Strg+Y)
meshedit-session-cancel = Abbrechen
meshedit-session-cancel-hint = Alle Änderungen der Sitzung verwerfen
meshedit-session-done = Fertig
meshedit-session-done-hint = Änderungen übernehmen und Editor schließen

## Align Scans window.

align-tab-auto = Auto
align-tab-manual = Manuell
align-constraint-free = Frei
align-constraint-free-hint = Scan in beliebige Richtung ziehen
align-constraint-z = Vertikal
align-constraint-z-hint = Nur entlang der Vertikalen ziehen
align-constraint-xy = Ebene
align-constraint-xy-hint = Nur in der horizontalen Ebene ziehen
align-manual-drag-hint = Scan ziehen, um ihn zu bewegen · Strg+Ziehen dreht ihn um seine Mitte, dem Cursor nach; am Rand rollt er
align-undo = Zurück
align-undo-hint = Einen Schritt zurück
align-redo = Wiederholen
align-redo-hint = Einen Schritt vor
align-prompt-moving = Bewegten Scan anklicken
align-prompt-other = Gleiche Stelle, anderer Scan
align-prompt-alternate = Passende Punkte anklicken
align-prompt-hint = Abwechselnd Punkte an gleichen Positionen beider Netze anklicken
align-prompt-drag = Scan ziehen
align-prompt-more = Noch ein Paar
align-orient-any = Egal
align-orient-facing = Gegen
align-orient-same = Gleich
align-prompt-placed = { $count ->
    [one] { $count } Pfeil gesetzt
   *[other] { $count } Pfeile gesetzt
}
align-back = Zurück
align-back-hint = Pfeil rückgängig — Rechtsklick in der Ansicht tut dasselbe
align-clear = Leeren
align-clear-hint = Alle Pfeile verwerfen und zwei Scans neu wählen — Scans bleiben wo sie sind
align-fit-perform = Ausrichten
align-fit-perform-hint = Netz auf die Pfeile bewegen — braucht mindestens zwei Pfeile
align-fit-refine = Best-Fit
align-fit-refine-hint = Die aktuelle grobe Position an nahen passenden Flächen verfeinern. Zuerst die Scans grob mit Punkten platzieren oder diesen Schritt überspringen, wenn sie schon nahe beieinander liegen. Ergebnis vor dem Bestätigen prüfen.
align-max-influence = Max. Einfluss
align-max-influence-hint = Nur Oberfläche innerhalb dieser Distanz zur festen Fläche wird auf der Abweichungskarte gemessen. Ein großer Wert kann das Ergebnis verschlechtern.
align-orientation-match = Flächenorientierung muss übereinstimmen
align-orientation-inverted = Flächenorientierung muss invertiert übereinstimmen
align-orientation-ignored = Flächenorientierung wird ignoriert
align-orientation-either-hint = Akzeptiert beide Richtungen. Berechnung dauert oft deutlich länger
align-exclude = Ausschließen
align-exclude-hint = Oberfläche malen, die das Matching ignorieren muss
align-commit-cancel = Abbrechen
align-commit-cancel-hint-moved = Alle Scans zurücksetzen und schließen — Strg+Z holt die Ausrichtung zurück
align-commit-cancel-hint-clean = Schließen ohne etwas zu ändern
align-commit-done = Fertig
align-commit-done-hint = Ausrichtung behalten und schließen — Scan exportieren zum Speichern

## Deviation map.

align-map-heatmap = Heatmap
align-map-heatmap-hint = Einen Scan nach Abstand zum anderen einfärben
align-map-requires-refine = Zuerst „Best-Fit-Matching“ ausführen
align-map-max = max
align-map-min = min
align-map-not-measured = nicht gemessen
align-map-not-measured-hint = Keine Oberfläche des anderen Scans in Reichweite dieser Vertices. Zahn oder Brücke nur auf einem Scan ist der übliche Grund, kein Fehler — dort gibt es nichts zu messen.

## Align roles, brush, mask commands, align status lines.

align-pair-decided = { $moving } → { $fixed }
align-pair-guessed = { $moving } → { $fixed } (Vermutung)
align-pair-hint-decided = { $moving } bewegt sich, { $fixed } bleibt
align-pair-hint-guessed = Noch nichts angeklickt, daher aus Dateireihenfolge geraten. Erster Klick entscheidet: { $moving } bewegt sich, { $fixed } bleibt
align-pair-swap = Tauschen
align-pair-swap-hint = Andersherum fitten — Pfeile wandern mit

align-brush-title = Pinsel
align-brush-close = Pinsel schließen — die Markierungen bleiben erhalten
align-brush-mesh-selection = Netzauswahl
align-brush-moving = Beweglich
align-brush-fixed = Fest
align-brush-both = Beide
align-brush-both-hint = Beide Scans bemalen und bearbeiten — der Scan unter dem Cursor nimmt den Strich an
align-brush-size = Größe
align-brush-inverse = Löschen
align-brush-inverse-hint = Einfaches Ziehen löscht statt zu markieren. Shift kehrt wieder um
align-brush-auto-radius = Auto-Radius
align-brush-auto-radius-hint = Radius des Netzbereichs an jedem Pfeilende
align-brush-size-status = Pinsel { $size } mm
align-status-no-summary = Keine vergleichbare Oberfläche

align-mask-fit-everywhere = Überall
align-mask-fit-everywhere-hint = Alle Markierungen löschen
align-mask-fit-everywhere-report =
    Markierungen gelöscht
    Matching auf dem ganzen Scan
align-mask-fit-everywhere-report-one = { $name }: Markierungen gelöscht
align-mask-fit-nowhere = Nirgends
align-mask-fit-nowhere-hint = Ganzes Netz markieren — Matching ohne Wirkung
align-mask-fit-nowhere-report =
    Ganzes Netz markiert
    Matching ohne Wirkung
align-mask-fit-nowhere-report-one = { $name }: ganzer Scan vom Matching ausgenommen
align-mask-invert = Umkehren
align-mask-invert-hint = Unmarkierte Bereiche markieren und umgekehrt
align-mask-invert-report = Markierungen invertiert
align-mask-invert-report-one = { $name }: Markierungen umgekehrt
align-mask-automatic = Auto
align-mask-automatic-hint = Nur kleine Bereiche an den Pfeilenden matchen
align-mask-automatic-report = Matching nur an den Pfeilenden
align-mask-automatic-report-one = { $name }: Matching nur um die Pfeilenden
align-mask-automatic-empty =
    Überall Matching
    der Bereich bedeckte den ganzen Scan, es wurde nichts ausgeschlossen

align-status-half-dropped = Halb gesetzter Pfeil verworfen
align-status-turned = Paar umgedreht
align-status-cleared = Paar geleert
align-status-two-scans = Zwei Scans in Ansicht — je einen Punkt zum Paaren anklicken
align-status-no-surface =
    Dort keine Fläche
    Punktwolke hat keine Oberfläche zum Paaren
align-status-moved = Punkt verschoben
align-status-wrong-scan =
    Dritter Scan
    Dieser Scan gehört nicht zum Paar — Leeren und von vorn
align-status-one-scan = Einer der Scans
align-status-place-first =
    Erst beide Scans anklicken
    Erst je einen Punkt pro Scan setzen
align-status-scaled =
    Skalierter Scan
    Dieser Scan trägt eine skalierte Platzierung, nicht ausrichtbar
align-status-pose-refused =
    Scan nicht verfügbar
    Anpassung fertig, aber der Scan dafür ist nicht mehr verfügbar
align-status-worker-unavailable =
    Ausrichtung gestoppt
    Ausrichtungs-Worker angehalten — Ausrichtung neu starten
align-fit-busy = Eine Anpassung läuft bereits — das Fenster wird frei, sobald sie fertig ist
align-status-measure-dropped =
    Messung verworfen
    Pinsel besitzt die Farben
align-status-measure-unavailable =
    Messung nicht angewendet
    Scan geändert; Best-Fit-Matching erneut ausführen
align-status-map-elsewhere =
    Heatmap entfernt
    Heatmap entfernt: hier kann sich die Lage ändern — Best-Fit-Matching erneut ausführen, um sie zurückzuholen

## Align result status lines.

align-status-measured = Heatmap aktualisiert
align-status-aligned-points = Nach Punkten ausgerichtet
align-status-aligned =
    Nach Punkten ausgerichtet
    zuerst „Best-Fit-Matching“ ausführen.
align-status-refined = Best-Fit-Matching bereit
align-status-remeasure =
    { $reason }
    Best-Fit-Matching erneut laufen lassen
align-status-settings-changed = Matching-Einstellungen geändert
align-status-visibility-changed = Sichtbarkeit eines ausgewählten Scans geändert
align-drag-moving = { $name } wird von Hand bewegt
align-drag-unrecorded =
    Nicht im Verlauf
    Von Hand bewegt, aber dieser Schritt landete nicht in der Historie — Strg+Z macht ihn nicht rückgängig
align-drag-moved =
    { $name } wurde { $moved } mm von Hand bewegt
    (Strg+Z macht rückgängig)
align-status-moved-hand = Von Hand bewegt
align-status-scan-changed = Der Scan hat sich geändert
align-status-hidden =
    { $name } ist ausgeblendet
    einblenden, um danach auszurichten
align-status-markings-changed = Markierungen geändert
align-status-place-arrow-first =
    Erst Pfeil setzen
    Erst mindestens einen Pfeil setzen, dann automatisch markieren

## Unsaved-work guards and error dialog buttons.

guard-replace-title = Bearbeitung läuft
guard-replace-headline-session = Nicht gespeichert: { $layer }
guard-replace-headline-one = 1 Ebene nicht gespeichert
guard-replace-headline-many = { $count } Ebenen nicht gespeichert
guard-replace-detail =
    Ungespeicherte Änderungen gehen verloren.
    Szenenöffnung schließt die Sitzung und verwirft ungespeicherte Änderungen.
guard-replace-destructive = Verwerfen und öffnen
guard-remove-headline = Nicht gespeichert: { $layer }
guard-remove-detail =
    Die Änderungen gehen verloren.
    Beim Entfernen der Ebene werden ungespeicherte Änderungen verworfen.
guard-remove-destructive = Verwerfen und entfernen
guard-save = Speichern…
guard-cancel = Abbrechen

error-retry-graphics = Erneut versuchen
error-close = Schließen
error-details = Fehlerdetails
error-copy-details = Details kopieren

about-website = Website
about-source = Quellcode
about-licenses = Drittlizenzen
about-license-kind = Apache License 2.0
about-graphics = Grafik: { $adapter }

## Mesh-edit operations, undo/redo, sculpt, measure, cut ruler, scene menu.

edit-select-faces-first = Erst Netzflächen auswählen
edit-no-changes = Keine Änderungen: { $layer }
edit-apply-failed-title = Auswahl konnte nicht bearbeitet werden
edit-apply-failed-summary = Auswahl konnte nicht bearbeitet werden: { $detail }
edit-selected-faces = { $faces ->
    [one] { $faces } Fläche ausgewählt
   *[other] { $faces } Flächen ausgewählt
}
edit-selected-faces-across = { $faces ->
    [one] { $faces } Fläche auf { $layers } Ebenen ausgewählt
   *[other] { $faces } Flächen auf { $layers } Ebenen ausgewählt
}

holes-nothing = Nichts zu schließen: { $layer }
holes-partial = { $segments }, nichts geschlossen: { $layer }
holes-closed = { $filled ->
    [one] { $filled } Loch geschlossen
   *[other] { $filled } Löcher geschlossen
}
holes-closed-detail = { $closed }: { $layer }
holes-closed-segments = { $closed } ({ $segments }): { $layer }
holes-seg-healed = { $n ->
    [one] { $n } Kerbe geheilt
   *[other] { $n } Kerben geheilt
}
holes-seg-border = Scangrenze offen gelassen
holes-seg-oversize-limit = { $n ->
    [one] { $n } Loch über dem Limit von { $limit } mm
   *[other] { $n } Löcher über dem Limit von { $limit } mm
}
holes-seg-oversize = { $n ->
    [one] { $n } Loch zu groß
   *[other] { $n } Löcher zu groß
}
holes-seg-damaged = { $n ->
    [one] { $n } beschädigter Rand übersprungen
   *[other] { $n } beschädigte Ränder übersprungen
}
holes-seg-partial = { $n ->
    [one] { $n } Loch nur teilweise in der Auswahl
   *[other] { $n } Löcher nur teilweise in der Auswahl
}
batchedit-delete = Auswahl gelöscht
batchedit-crop = Auf Auswahl zugeschnitten
batchedit-cut = Auswahl in neue Ebene geschnitten
batchedit-separate = Auswahl getrennt
batchedit-invert = Normalen umgekehrt
batch-close-holes = Sichere Innenlöcher geschlossen
batch-delete = Auswahl gelöscht
batch-crop = Auf Auswahl zugeschnitten
batch-cut = Auswahl geschnitten
batch-separate = Auswahl getrennt
batch-edited = Auswahl bearbeitet
batchedit-edited = Ebene bearbeitet
edit-applied-status = { $action }: { $layer }
batchedit-status = { $label } auf { $n ->
    [one] { $n } sichtbarer Ebene
   *[other] { $n } sichtbaren Ebenen
}

select-covers-all = Auswahl deckt bereits das ganze Netz ab: { $layer }
select-covers-remove = Auswahl deckt das ganze Netz ab — stattdessen Ebene entfernen: { $layer }
select-splits = Auswahl zerfällt in { $parts } Teile — Auswahl verfeinern: { $layer }
select-texture-budget = Trennen in { $parts } Teile würde die Textur über das Speicherlimit kopieren — Auswahl verfeinern: { $layer }
select-faces-cannot = Flächen nicht wählbar: { $layer }

undo-nothing = Nichts rückgängig zu machen
redo-nothing = Nichts zu wiederholen
undo-undid = Netzbearbeitung rückgängig: { $layer }
undo-unavailable = Rückgängig nicht möglich — Szene hat sich seitdem geändert: { $layer }
redo-redid = Netzbearbeitung wiederholt: { $layer }
redo-unavailable = Wiederholen nicht möglich — Szene hat sich seitdem geändert: { $layer }

sculpt-armed-addremove = Hinzufügen/Entfernen: ziehen zum Aufbauen, Shift trägt ab; Strg/⌘+Shift ebnet kleine Oberflächendetails
sculpt-armed-smooth = Glätten: ziehen zum Entspannen, Shift verstärkt die Glättung
sculpt-off = Sculpting aus
sculpt-applied-undo = Sculpting angewendet (Strg+Z macht rückgängig)
sculpt-applied-locked = Sculpting angewendet (nicht rückgängig: Snapshot zu groß)
sculpt-failed-title = Sculpting fehlgeschlagen
sculpt-failed = Diese Ebene lässt sich nicht sculpten: { $detail }
sculpt-worker-stopped = Sculpt-Worker angehalten: { $detail }
sculpt-preparing = Sculpting wird vorbereitet…
sculpt-nonuniform-scale = Sculpting benötigt ein gleichmäßig skaliertes Netz
sculpt-failure-worker-panicked = Sculpt-Worker abgestürzt: { $detail }
sculpt-failure-spawn = Sculpt-Worker konnte nicht gestartet werden: { $detail }
sculpt-failure-kernel-pool = Sculpt-Kernel-Pool konnte nicht erstellt werden: { $detail }
sculpt-failure-missing-undo-baseline = Für den Sculpt-Strich gibt es keine Undo-Basis
sculpt-failure-shadow-poisoned = Sculpt-Schatten-Sperre ist vergiftet
sculpt-failure-shadow-shape = Sculpt-Schatten entspricht nicht mehr dem aktuellen Netz
sculpt-failure-invalid-vertex-index = Sculpt-Worker lieferte einen ungültigen Vertex-Index
sculpt-failure-worker-state-poisoned = Sculpt-Workerstatus beschädigt — Sculpting neu starten
sculpt-failure-vertex-count-changed = Das Sculpt-Ergebnis hat die Vertex-Anzahl verändert
sculpt-failure-topology-rebuild = Wiederherstellung der Sculpt-Topologie fehlgeschlagen: { $detail }
sculpt-worker-unavailable = Sculpt-Worker nicht verfügbar
sculpt-input-overflow = Sculpt-Strich abgebrochen: Zu viele schnelle Pinseländerungen. Bitte Strich wiederholen.
sculpt-finishing = Strich wird fertiggestellt…
sculpt-finishing-history = Sculpting vor Historienwechsel fertigstellen…
sculpt-lasso-armed = Lasso aktiv: Klick oder Ziehen umreißt; Enter, Doppelklick oder Startklick schließt
sculpt-lasso-off = Lasso aus
sculpt-object-on = Objektauswahl: Objekt für Gesamtauswahl anklicken
sculpt-object-off = Objektauswahl aus
sculpt-selection-cleared = Auswahl gelöscht
sculpt-through-on = Netzdurchgreifende Auswahl
sculpt-through-off = Oberflächenauswahl

## Session close-outs and layer shortcuts.
session-applied = Netzbearbeitungssitzung übernommen
session-reverted = Netzbearbeitungssitzung verworfen
edit-session-busy = Erst Bearbeitungssitzung beenden oder abbrechen
layers-none-hidden = Keine ausgeblendeten Ebenen
layer-opaque-again = Wieder opak: { $label }
layer-translucent = Transparent: { $label } (Shift+Mittelklick stellt wieder her)
layer-restored = Wieder eingeblendet: { $label }
layer-hidden = Ausgeblendet: { $label } (Shift+Strg+Mittelklick stellt wieder her)
layer-unnamed = Ebene { $n }
layer-removed = Ebene entfernt: { $label }
layer-face-selection = Flächenauswahl: { $label }

measure-distance = Abstand: { $len }
measure-perpendicular = Lot: { $len }
measure-to-line = Bis zur Linie: { $len }, Winkel { $angle }
measure-line-angle = Ende auf einer Linie
measure-line-angle-free = Beliebiger Winkel
measure-line-angle-right = 90°
measure-line-angle-hint = Wie ein Lineal auf die Messlinie eines anderen Lineals trifft. Bei beliebigem Winkel liegt das Ende dort, wo auf die Linie geklickt wird, und der Winkel wird angezeigt; bei 90° ist es der Lotfußpunkt.
measure-line-angle-shift = wechselt, solange gedrückt
measure-thickness = Wandstärke: { $len }
measure-open-wall = Offene Oberfläche: keine Gegenwand entlang der Innennormale
measure-open-no-opposite-wall = offen: keine gegenüberliegende Wand
measure-cannot-probe = Hier nicht messbar: degenerierte Geometrie
measure-cleared = Messungen gelöscht

cut-lines = Linien
section-panel-title = Schnitt
cut-mesh = Netz
cut-dist = Dist
cut-dist-hint = Abstand: zwei Punkte anklicken
cut-thick = Dicke
cut-thick-hint = Wandstärke: einen Konturpunkt anklicken
cut-close-section = Schnitt schließen
cut-snap = Fang
cut-snap-hint = Magnet: Klicks rasten auf der Schnittkontur ein
cut-empty = Keine Schnittmenge
cut-footer-distance = Ziehen = Schwenken · Klick 2 Pkte = Abstand · Rechtsklick löscht · Rad = Zoom
cut-footer-thickness = Ziehen = Schwenken · Klick Kontur = Wandstärke · Rechtsklick löscht · Rad = Zoom

## Bridge split panel and align session close-outs.

bridge-panel-title = Brückentrennung
bridge-mode-place = Scheibe setzen
bridge-mode-calculating = Berechnet…
bridge-mode-ready = Bereit
bridge-mode-failed = Trennversuch fehlgeschlagen
bridge-kerf = Schnittfuge
bridge-disc-size = Scheibengröße
bridge-cancel = Abbrechen
bridge-apply = Brücke trennen
bridge-err-miss = Scheibe verfehlt die Brücke. In den Konnektor schieben.
bridge-err-tangent = Scheibe berührt nur die Oberfläche. Durch den Konnektor schieben.
bridge-err-small = Scheibendurchmesser { $have } mm; mindestens { $need } mm nötig.
bridge-err-limit = Dieser Schnitt braucht eine { $need }-mm-Scheibe, über dem { $max }-mm-Limit.
bridge-err-no-result = Trennung mit erhaltener Quellfläche versucht, kein brauchbares Ergebnis. Originalnetz behalten.
bridge-err-invalid-cut = Trennung versucht, aber Schnitt nicht validierbar. Originalnetz behalten.
bridge-err-invalid-side = Trennung versucht, aber { $side } nicht validierbar. Originalnetz behalten.
bridge-err-gap = Trennung versucht, aber Spalt nicht erhalten. Originalnetz behalten.
bridge-err-empty = Gewählte Ebene hat kein Dreiecksnetz zum Trennen.
bridge-err-invalid = Scheibeneinstellungen ungültig. Werkzeug zurücksetzen und erneut versuchen.
bridge-err-unusable = Trennung ohne brauchbares Ergebnis. Originalnetz behalten.

align-session-canceled = Ausrichtung abgebrochen — alle Scans zurück (Strg+Z holt sie zurück)
align-session-closed = Ausrichtung geschlossen
align-session-closed-running = Ausrichtung geschlossen — eine Anpassung lief noch und wurde verworfen, Scans wie zuletzt gesehen
align-session-kept = Ausrichtung behalten — Scan speichern für die Platte

recent-clear = Zuletzt verwendete löschen
jump-list-recent-scans = Letzte Scans

scene-already-origin = Alle Ebenen bereits in Ausgangsposition
scene-positions-reset = Ebenenpositionen zurückgesetzt (Strg+Z macht rückgängig)

## Settings panel, bridge split, render error, tint.

settings-header = Einstellungen
settings-section-files = Dateien & Export
settings-remember-export = Exportordner merken
settings-remember-export-hint = Gleichen Ordner nach Neustart verwenden
settings-section-scene = Ansicht & Navigation
settings-frame-on-open = Szene beim Öffnen einpassen
settings-frame-on-open-hint = Kamera auf Heimansicht zurücksetzen, wenn eine neue Datei die Szene ersetzt
settings-double-click = Doppelklick zentriert Ansicht
settings-double-click-hint = Doppelklick zentriert die Kamera auf den gewählten Punkt
settings-orbit = Orbitgeschwindigkeit
settings-orbit-hint = Wie schnell die Ansicht bei gedrückter rechter Maustaste kreist
settings-zoom = Zoomgeschwindigkeit
settings-zoom-hint = Wie stark jede Raststufe zoomt
settings-scroll = Scrollen
settings-scroll-pan = Verschieben
settings-scroll-zoom = Zoomen
settings-background = Hintergrund
settings-bg-gray = Grau
settings-bg-white = Weiß
settings-bg-dark = Dunkel
settings-ghost = Abgetrennte Seite als Geist
settings-ghost-hint = In der Schnittansicht die entfernte Seite transparent zeigen
settings-measurements = Messungen
settings-section-appearance = Darstellung
settings-theme = Design
settings-theme-light = Hell
settings-theme-dark = Dunkel
settings-scale = UI-Skalierung
settings-scale-hint = Skaliert alle Elemente; 1,0 behält Systemstandard
settings-section-mesh = Netzbearbeitung
settings-remember-brush = Sculpt-Pinsel merken
settings-remember-brush-hint = Größen- und Stärkeregler zwischen Sitzungen behalten
settings-section-updates = Updates
settings-check-auto = Beim Start automatisch prüfen
settings-check-now = Jetzt prüfen
settings-check-disabled-hint = Updateprüfungen sind per Umgebung deaktiviert
settings-check-busy-hint = Eine Updateprüfung läuft bereits
settings-update-disabled = Per Umgebung deaktiviert
settings-update-checking = Prüfe…
settings-update-current = Aktuell
settings-update-skipped = Version übersprungen
settings-update-failed = Konnte nicht prüfen
settings-save-error = Einstellungen konnten nicht gespeichert werden. Neuer Versuch…
settings-save-error-hint = Einstellungsdatei derzeit nicht verfügbar
settings-shortcuts = Tastenkürzel
settings-shortcuts-hint = Tastatur- und Mausreferenz (F1)
settings-about = Über OccluView

bridge-busy = Brückentrennung erst beenden oder abbrechen
bridge-active = Brückentrennung bereits aktiv
bridge-target-gone = Ziel der Brückentrennung nicht mehr verfügbar
bridge-needs-mesh = Brückentrennung braucht ein sichtbares Dreiecksnetz
bridge-place-disc = Brückentrennung: Trennscheibe setzen
bridge-canceled-scene = Brückentrennung abgebrochen: Szene geschlossen
bridge-canceled-camera = Brückentrennung abgebrochen: Kamera nicht verfügbar
bridge-canceled-changed = Brückentrennung abgebrochen: Quellnetz geändert
bridge-canceled = Brückentrennung abgebrochen
bridge-calculating = Brückentrennung: berechnet…
bridge-unavailable = Brückentrennung vorübergehend nicht verfügbar
bridge-preview-stale = Vorschau der Trennung veraltet
bridge-not-applied = Brückentrennung nicht angewendet
bridge-complete = Brückentrennung abgeschlossen
bridge-complete-surface = Brückentrennung abgeschlossen (Oberflächenergebnis; natürliche Ränder erhalten)
bridge-complete-locked = Brückentrennung abgeschlossen (nicht rückgängig: Snapshot zu groß)

render-failed-title = Szene konnte nicht gerendert werden
render-failed-summary = Datei geöffnet, aber Viewport nicht renderbar.
render-failed-status = Rendern fehlgeschlagen

tint-choose = Tönung wählen
tint-group-model = Modell
tint-group-overlays = Kontrastüberlagerungen
tint-color-stone-iv = Stein IV
tint-color-baked = Gebrannt
tint-color-plaster = Putz
tint-color-sage = Salbei
tint-color-wax = Wachs
tint-color-glacier = Gletscher
tint-color-coral = Koralle
tint-color-mint = Minze
tint-color-lilac = Flieder
tint-color-amber = Bernstein
tint-color-cobalt = Kobalt
tint-color-tangerine = Mandarine
tint-color-violet = Violett
tint-color-lime = Limette
tint-color-teal = Petrol
tint-color-magenta = Magenta
tint-color-crimson = Karmesinrot
tint-color-slate = Schiefer

## Transient status messages: brush, lasso, loading, GPU, align jobs.
brush-no-mesh = Je einen Punkt auf beiden Netzen anklicken, dann malen
lasso-dropped = Lassokontur verworfen
lasso-needs-points = Lasso braucht mindestens 3 Punkte
loading-scene = Szene lädt…
gpu-failed-status = Grafiktreiber meldet ein Problem
gpu-retry-status = Grafik wird erneut versucht — bleibt das Problem, Arbeit speichern und OccluView neu starten
gpu-failed-title = Grafikproblem
gpu-failed-summary = Der Grafiktreiber meldet ein Problem beim Zeichnen. Die Ansicht kann unvollständig sein. Arbeit speichern und OccluView neu starten, falls es wiederkehrt.
align-job-align = Richte aus…
align-job-refine = Verfeinere…
align-job-measure = Messe…
align-markings-dropped =
    Markierungen verworfen
    Scanoberfläche hat sich seitdem geändert

## Worker-built align failures.

align-fail-no-surface-fixed =
    Fest: keine Fläche
    Fixer Scan ohne brauchbare Oberfläche
align-fail-no-surface-moving =
    Bewegt: keine Fläche
    Bewegter Scan ohne brauchbare Oberfläche
align-fail-recolor =
    Heatmap verworfen
    Messung vor dem Einfärben verworfen
align-fail-unobservable =
    Heatmap unzuverlässig
    Die Oberfläche reicht für eine verlässliche Abweichungskarte nicht aus
align-fail-unvalidated =
    Scans zu groß
    Bester Fit wurde nicht ausgeführt — die Scans sind zu groß oder die Prüfung hat zu lange gedauert
align-fail-incomplete =
    Best-Fit unvollständig
    Bester Fit wurde nicht abgeschlossen. Bitte erneut ausführen.
align-reject-toofew =
    Mehr Pfeile nötig
    Weitere Pfeilpaare setzen oder Scans näher platzieren
align-reject-toomany =
    Zu viele Pfeile
    Höchstens 128 Pfeilpaare für die Ausrichtung verwenden
align-reject-unpaired =
    Jeden Pfeil abschließen
    Beide Seiten jedes Pfeilpaares vervollständigen
align-reject-degenerate-plain =
    Punkte weiter verteilen
    Matching-Punkte über die Fläche verteilen
align-reject-unit =
    Verschiedene Einheiten
    Scans verwenden unterschiedliche Einheiten
align-reject-apart =
    Scans zu weit auseinander
    Pfeilpaare prüfen und Scans näher platzieren
align-reject-inconsistent =
    Pfeile widersprechen sich
    Die Pfeile widersprechen sich — prüfen, ob jeder Pfeil denselben Punkt auf beiden Scans verbindet
align-reject-nonfinite =
    Ungültiger Punkt
    Ausgewählter Punkt oder Oberfläche ist ungültig
align-status-stepped = Durch Historie gegangen
align-status-moving-hand = Von Hand bewegt

## Okklusalkontakte: Rechtsklick auf einen Scan zeigt, wo er auf seinen Antagonisten trifft.
## Marken malen nur das Kontaktband; Annäherung malt das weitere Abstands- und Tiefenfeld.
layer-menu-contacts = Kontakte anzeigen
layer-menu-hide-contacts = Kontakte ausblenden

contact-title = Okklusalkontakte
contact-close-hint = Lesung schließen und die Marken von beiden Scans nehmen
contact-against = { $subject } gegen { $antagonist }
contact-unknown-layer = ein Scan, der nicht mehr geöffnet ist

contact-mode-marks = Kontakte
contact-mode-marks-hint = Wo die Flächen sich berühren, nach Kontakttiefe gefärbt — der Rest bleibt frei, wie Artikulationspapier ihn lässt
contact-mode-approach = Annäherung
contact-mode-approach-hint = Wie nah der Gegenscan überall ist, einschließlich Kontakttiefe

contact-load-label = rot bei
unit-um-suffix = µm
unit-mm-suffix = mm
unit-mm2-suffix = mm²
unit-inches-suffix = in
measure-not-available = k. A.
sculpt-prepare-worker-stopped = Der Vorbereitungs-Worker für das Modellieren wurde unerwartet beendet.
contact-load-hint = Die Tiefe, bei der diese Skala Rot erreicht. Verschieben färbt die bereits gemessene Karte neu ein, ohne neue Messung.
contact-flatten = Eine Farbe je Kontakt
contact-flatten-hint = Jede Kontaktfläche auf ihren tiefsten Punkt reduzieren. Aus behält die Tiefenverteilung innerhalb jeder Marke.
# Label above the list of layers a contact reading can be measured against.
contact-antagonist-pick = Gemessen gegen
contact-antagonist-pick-hint = Der nächste Scan wird automatisch gewählt. Eine andere Ebene wählen, um dagegen zu messen.

contact-legend-deepest = { $mm } mm in den Biss

contact-stats-area = Kontaktfläche
contact-stats-contacts = Kontakte
contact-stats-deepest = Am tiefsten

contact-readout-gap = Abstand
contact-readout-load = Tiefe

contact-status-measuring = Messung…
contact-status-measuring-hint = Die beiden Flächen werden gegeneinander gelesen
contact-status-remeasuring = Erneute Messung…
contact-status-remeasuring-hint = Ein Scan hat sich bewegt, die Abstände haben sich geändert. Die Karte wird neu gelesen.
contact-status-needs-second = Eine Kontaktlesung braucht einen zweiten sichtbaren Scan zum Messen
contact-status-needs-second-hint = Den Gegenscan öffnen oder wieder einblenden und die Lesung starten
contact-probe-none = Kein Scanpunkt unter dem Zeiger; Punkt auf einem der Scans überfahren und P drücken
contact-status-subject-unusable = Der Scan, um den es in dieser Lesung geht, lässt sich gerade nicht messen
contact-status-subject-unusable-hint = Wieder einblenden oder als Dreiecksnetz belassen — die Lesung läuft weiter
contact-status-antagonist-unusable = Der Scan, gegen den gemessen wird, lässt sich gerade nicht messen
contact-status-antagonist-unusable-hint = Wieder einblenden oder als Dreiecksnetz belassen — die Lesung läuft weiter
contact-status-no-overlap = Die Scans liegen zu weit auseinander
contact-status-no-overlap-hint = Auf keiner der beiden Flächen lag etwas in Reichweite der Lesung. Prüfen, ob die Scans in Okklusion stehen.
contact-status-no-surface = Einer der beiden Scans hat keine Fläche zum Messen
contact-status-worker-failed = Die Messung wurde nicht abgeschlossen
contact-status-failed-hint = Erneut lesen; scheitert es weiter, muss das Paar eventuell zuerst repariert werden.
contact-retry = Erneut lesen

contact-opened = Kontakte auf { $label } werden gelesen
contact-closed = Kontaktlesung geschlossen
help-section-contacts = Okklusalkontakte
help-hintline-contacts = Rechtsklick auf eine Ebene · Kontakte anzeigen · Regler „rot bei“ färbt neu · Esc schließt
help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites = Die Okklusalkontakte gegen den Gegenscan lesen
help-hint-contacts-read-the-contact-depth-under-the-cursor = Die Kontakttiefe unter dem Zeiger lesen, auf beiden Zahnbögen
help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded = Die Tiefe verschieben, bei der die Skala Rot erreicht
help-hint-contacts-switch-between-marks-only-and-the-whole-approach = Zwischen nur Marken und der ganzen Annäherung wechseln
help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans = Die Lesung schließen und die Marken von beiden Scans nehmen
help-hint-contacts-pin-the-depth-at-the-pointer = Kontakttiefe am Punkt unter dem Zeiger fixieren oder lösen
contact-legend-gap = Abstand bis { $mm } mm
contact-stats-balance = Fläche je Seite
contact-stats-balance-hover = Kontaktfläche geteilt an der Mittellinie: vor / hinter der Linie
layer-menu-contacts-unavailable = Eine Kontaktlesung braucht zwei sichtbare Dreiecksnetze — zuerst den Gegenscan einblenden oder öffnen

contact-details = Details
contact-details-hint = Die Zahlen und die Regel „eine Farbe pro Kontakt“
contact-details-close = Details ausblenden

load-units-ambiguous = Einheiten nicht bestätigt: Das Format deklariert Meter, Scanner exportieren aber meist Millimeter — { $suggestion }
load-units-suggest-meters = die Größe deutet auf Meter hin, das Modell ist also etwa 1000x zu klein
load-units-suggest-millimeters = die Größe deutet auf Millimetrzahlen hin, so wurde es gelesen
load-units-unclear = die Größe entscheidet es nicht; mit einem bekannten Maß prüfen

shell-preview-open = In OccluView öffnen
shell-preview-fit-view = Ansicht einpassen
shell-preview-wireframe = Drahtgitter

## Two-scene workspace and layer transfer.
workspace-scene-name = Szene { $number }
workspace-scenes = Szenen
workspace-scene-new = Neue Szene erstellen
workspace-two-views = Zwei Ansichten
workspace-fullscreen = Nur diese Szene anzeigen
workspace-divider = Szenenbreite
workspace-drop-title = Szene auswählen
workspace-drop-description = Wo sollen diese Dateien hinzugefügt werden?
workspace-cancel = Abbrechen
workspace-close = Szene schließen
workspace-close-title = Ungespeicherte Änderungen
workspace-close-question = Änderungen in { $scenes } speichern?
workspace-close-detail =
    Ungespeicherte Änderungen gehen verloren.
    Warten, bis laufende Änderungen abgeschlossen sind, bevor gespeichert wird. Beim Verwerfen wird ohne Speichern geschlossen.
workspace-discard-close = Verwerfen und schließen
workspace-two-scene-limit = Dieser Arbeitsbereich unterstützt zwei Szenen.
layers-row-drag-hint = Klicken, um die Ebene zu fokussieren; ziehen, um sie in eine andere Szene zu verschieben
workspace-layer-move-new-scene = Ebene in eine neue Szene verschieben
workspace-layer-move-scene = Ebene nach { $scene } verschieben

help-workspace-switch = Aktive Szene wechseln
help-workspace-drag = Ebene in eine andere Szene verschieben oder am linken oder rechten Rand eine Szene erstellen
help-workspace-divider = Szenenbreite ändern; Pos1 stellt gleiche Breiten wieder her

workspace-wait-edit = Zuerst die Bearbeitung in beiden Szenen beenden oder verwerfen.
workspace-wait-load = Warten, bis die Szenen geladen sind.
workspace-wait-gesture = Zuerst die aktuelle Mausgeste beenden.
workspace-history-order = Zuerst die späteren Änderungen in der anderen Szene rückgängig machen.
workspace-history-budget = Für diese Aktion reicht der Speicher der Rückgängig-Historie nicht aus.
workspace-stale-target = Die Szene oder Ebene ist nicht mehr verfügbar.
workspace-close-dialog = Zuerst den geöffneten Dialog schließen.
workspace-import-cancelled = Ausstehende Importe wurden beim Schließen ihrer Szene abgebrochen.

## Align fit outcome messages.
align-fit-outdated =
    Scans geändert
    Die Scans haben sich während des Matchings geändert
    bitte erneut starten
align-fit-unsure =
    Das Matching ist unsicher
    auf der Heatmap prüfen
align-input-nonfinite =
    Ungültige Eingabe
    Ungültige Zahl: { $field } an Position { $index }.

layer-units-unverified = Einheiten nicht bestätigt
layer-units-use-mm = Millimeter bestätigen (Maßstab beibehalten)
layer-units-use-meters = Meter bestätigen (Maßstab ×1000)
layer-units-confirmed = Einheiten der Ebene bestätigt. Rückgängig stellt die vorherige Interpretation wieder her.
measure-units-unverified = Einheiten nicht bestätigt: Die markierte Ebene vor der Verwendung von Messungen prüfen.
layer-units-source-scope = Gilt für alle Teile dieser Quelle in dieser Szene. Andere Szenen behalten ihre eigenen Einheitenentscheidungen.
load-units-multiple = Die Einheiten mehrerer Ebenen sind nicht bestätigt. Das Menü jeder markierten Ebene prüfen.
load-material-color-ignored = Die Materialfarbe der OBJ-Datei wird nicht angezeigt; der Scan behält seine eigenen Farben

## Startup notices, transfer and export diagnostics.

startup-failure-heading = Startfehler
startup-fatal-title = OccluView konnte nicht starten
startup-fatal-heading = OccluView konnte nicht fortfahren.
startup-fatal-report-saved = Ein Absturzbericht wurde gespeichert unter:
startup-fatal-report-none = Es konnte kein Absturzbericht geschrieben werden.
startup-diagnostics-title = OccluView Grafikdiagnose
startup-diagnostics-saved = Grafikdiagnose wurde gespeichert unter:
startup-diagnostics-none = Es konnte kein Diagnosebericht geschrieben werden.
startup-diagnostic-report-label = Diagnosebericht:
startup-native-path-peer-unsupported = Die laufende OccluView-Kopie kann keine nativen Dateipfade annehmen. Schließen und die aktualisierte Kopie erneut öffnen.
startup-native-path-handoff-unconfirmed = OccluView hat die native Dateianfrage nicht bestätigt. Sie ist möglicherweise bereits in der Warteschlange; vor dem Schließen die laufende Kopie prüfen und die aktualisierte Kopie erneut öffnen.
crash-report-title = OccluView Absturzbericht
crash-report-version-label = Version
crash-report-thread-label = Thread
crash-report-location-label = Ort
crash-report-non-string-payload = Absturz ohne Textmeldung
crash-report-unknown-location = unbekannter Ort
crash-report-unnamed-thread = unbenannt

load-error-open-failed = Öffnen fehlgeschlagen
load-error-add-failed = Hinzufügen fehlgeschlagen
detail-files-label = Dateien:
detail-error-label = Fehler:
detail-layer-label = Ebene:
detail-path-label = Pfad:
load-format-reader-failed = Formatleser fehlgeschlagen
load-loader-start-failed-heading = Ladethread konnte nicht gestartet werden
load-scene-start-failed-heading = Szene konnte nicht gestartet werden
load-loader-stopped = Szenenlader wurde beendet, ohne ein Ergebnis zu liefern
edit-apply-failed-details-heading = Mehrschichtige Auswahlbearbeitung fehlgeschlagen
repair-edit-failed-details-heading = Ebenenbearbeitung fehlgeschlagen

mesh-export-failed-details-heading = Ebenenexport fehlgeschlagen
mesh-export-unsupported-format-none = Nicht unterstütztes Exportformat; wähle eine Ausgabedatei mit der Endung .ply, .stl oder .obj
mesh-export-unsupported-format = Nicht unterstütztes Exportformat .{ $extension }; verwende .ply, .stl oder .obj
mesh-export-invalid-action = Ebenenexport erhielt eine Nicht-Export-Aktion
mesh-export-layer-unavailable = Ebene { $index } ist nicht mehr verfügbar
mesh-export-identity-changed = Ebenenidentität hat sich vor dem Export geändert
export-units-unconfirmed = Die Einheiten einer markierten Ebene sind nicht bestätigt, daher ist ihre Größe unbekannt. Im Menü dieser Ebene Millimeter oder Meter bestätigen und erneut speichern
dialog-filter-stl-mesh = STL-Netz
dialog-filter-ply-mesh = PLY-Netz
dialog-filter-obj-mesh = OBJ-Netz
export-scene-error-mixed = Ein Szenenexport kann Dreiecksnetze und Punktwolken nicht mischen; exportiere diese Ebenen einzeln
export-scene-error-too-many-vertices = Die zusammengeführte Szene hat zu viele Scheitelpunkte für ein Netz
export-scene-error-invalid = Die zusammengeführte Szene hat die Netzprüfung nicht bestanden
export-scene-failed-details-heading = Szenenexport fehlgeschlagen
export-layers-failed-summary = { $failed ->
    [one] { $failed } Ebenenexport fehlgeschlagen
   *[other] { $failed } Ebenenexporte fehlgeschlagen
}
export-layers-failed-details-heading = Stapel-Ebenenexport fehlgeschlagen
export-too-many-collisions = zu viele gleichzeitige Namenskollisionen beim Export

workspace-scene-fallback = Szene
workspace-scene-create-failed = Szene konnte nicht erstellt werden: { $detail }
workspace-scene-separate-viewport = Die neue Szene braucht einen eigenen Ansichtsbereich.
workspace-transfer-same-scene = Wähle eine andere Szene für die Ebene.
workspace-transfer-viewport-in-use = Dieser Ansichtsbereich wird bereits verwendet.
workspace-transfer-scene-id-in-use = Diese Szenenidentität wird bereits verwendet.
workspace-transfer-commit-failed = Transferverlauf konnte nicht übernommen werden ({ $detail }); Rollback: { $rollback }
workspace-transfer-rollback-complete = abgeschlossen
workspace-transfer-empty = Wähle mindestens eine Ebene zum Verschieben.
workspace-transfer-source-closed = Die Quellszene ist nicht mehr geöffnet.
workspace-transfer-destination-closed = Die Zielszene ist nicht mehr geöffnet.
workspace-transfer-self = Eine Szene kann keine eigene Ebene aufnehmen.
workspace-transfer-layer-changed-scenes = Eine Ebene hat die Szene gewechselt, bevor der Transferverlauf angewendet wurde.
workspace-transfer-already-in-destination = Eine übertragene Ebene existiert bereits in der Zielszene.
workspace-transfer-source-layer-gone = Die Quellebene ist während des Transfers verschwunden.
workspace-transfer-payload-missing-layer = Der Transferinhalt hat eine ausgewählte Ebene verloren.
workspace-transfer-layer-not-in-destination = Eine übertragene Ebene ist nicht mehr in der Zielszene.
workspace-transfer-already-in-source = Eine übertragene Ebene existiert bereits in der Quellszene.
workspace-transfer-destination-layer-gone = Die Zielebene ist während des Rückgängigmachens verschwunden.
workspace-transfer-source-empty = Die Quellszene hat keine Ebenen zum Verschieben.
workspace-transfer-duplicate-layer = Eine Ebene wurde mehrfach ausgewählt.
workspace-transfer-layer-missing = Eine der ausgewählten Ebenen ist nicht mehr in der Quellszene.
workspace-transfer-destination-contains-layer = Die Zielszene enthält bereits eine der ausgewählten Ebenen.
workspace-transfer-destination-metadata-missing = Die Metadaten der erstellten Zielszene sind nicht verfügbar.
workspace-transfer-restore-failed = Die Zielszene konnte nicht wiederhergestellt werden: { $detail }
workspace-transfer-history-changed = Der Transferverlaufseintrag hat sich während der Navigation geändert.
workspace-transfer-rekey-failed = { $detail }; Rollback: { $rollback }

render-failed-details-heading = Rendern fehlgeschlagen
gpu-failed-details-heading = nicht abgefangener wgpu-Fehler

update-check-worker-stopped = Der Update-Prüf-Worker wurde unerwartet beendet.
update-download-worker-stopped = Der Update-Download-Worker wurde unerwartet beendet.
update-no-download-dir = Kein privates Verzeichnis für den Download verfügbar.
update-download-start-failed = Update-Download konnte nicht gestartet werden: { $detail }
