## OccluView Italian catalog.
## Keys, attributes and variables must match en.ftl exactly.

app-window-title = OccluView 3D Viewer
align-panel-title = Allinea le scansioni
meshedit-window-title = Editing delle mesh

settings-language-label = Lingua
settings-language-auto = Lingua di sistema
settings-language-auto-current = Lingua di sistema — { $language }
settings-language-catalog-fallback = { $tag } non è disponibile; viene usato l’inglese.
settings-language-save-error = Lingua non salvata. Riprovo…

about-title = Su OccluView
about-tagline = Visualizzatore di scansioni dentali
about-version = Versione { $version }

update-window-title = Aggiornamento di OccluView
update-available-title = Aggiornamento disponibile
update-available-body = Versione { $version } disponibile
update-current-version = Hai la { $version }.
update-download = Scarica aggiornamento
update-open-release = Apri la pagina di release
update-later = Più tardi
update-skip = Salta questa versione
update-skip-tooltip = Non proporre più questa versione; verrà proposta la prossima
update-downloading = Scaricamento di OccluView { $version }
update-ready-title = OccluView { $version } pronto
update-ready-hint-windows =
    OccluView si chiuderà.
    Installer verificato. OccluView si chiuderà mentre Windows applica l’aggiornamento.
update-ready-hint-other =
    Si aprirà l’installatore.
    Pacchetto verificato. Si aprirà l’installer di sistema — conferma lì.
update-install-close = Installa e chiudi
update-save-first =
    Prima salva le modifiche.
    Salva le modifiche e termina lo strumento attivo prima di installare.
update-failed-title = Aggiornamento fallito
update-dismiss = Ignora

error-open-title = Impossibile aprire il file
error-add-title = Impossibile aggiungere il file

## Help surface. Gesture mapping is fixed; key and button names are localized.

help-title = Controlli da tastiera e mouse
help-close = Chiudi
help-gesture-rmb-drag = Trascina DX
help-gesture-mmb-drag = Trascina CM
help-gesture-wheel-pinch = Rotella / pizzico
help-gesture-mmb-click = Clic CM
help-gesture-mmb-scene-tab = CM: scheda scena
help-gesture-open = Ctrl/Command+O
help-gesture-undo = Ctrl/Command+Z
help-gesture-redo = Ctrl/Command+Y / Ctrl/Command+Shift+Z
help-gesture-delete = Canc

help-basic-tools = Modifica / Allinea / Vista in sezione
help-basic-sculpt = Aggiungi/Rimuovi / Leviga
help-basic-close-scene = Chiudi la scena dalla scheda o dal titolo
workspace-middle-close-hint = Clic centrale per chiudere la scena
help-section-navigation = Navigazione
help-section-tools = Strumenti
help-section-mesh-editing = Editing delle mesh
help-section-sculpt = Scultura
help-section-align-measure = Allineamento e misura
help-section-cut-view = Vista in sezione
help-section-layers-preview = Livelli e anteprima di Explorer

help-hintline-navigation = Trascina DX orbita · CM pan · rotella/pizzico zoom · clic CM fuoco
help-hintline-navigation-macos-pan = Trascina DX orbita · CM pan · scorrimento trackpad sposta · rotella/pizzico zoom · clic CM fuoco
help-hintline-navigation-macos-zoom = Trascina DX orbita · CM pan · scorrimento trackpad ingrandisce · rotella/pizzico zoom · clic CM fuoco
help-hintline-mesh-editing = Clic SX seleziona · Shift+clic deseleziona · rettangolo · Ctrl+Z annulla
help-hintline-sculpt = SX scolpisce · Shift cambia modo · Shift+rotella misura · Ctrl+rotella forza
help-hintline-align = SX piazza · Ctrl/Command+trascina ruota · Shift+trascina cancella · DX annulla
help-hintline-cut = SX pianta o sposta · Ctrl+rotella in Sezione ridimensiona · F ribalta · Esc chiude
help-hintline-measure = SX misura · DX pulisce · rotella zoom · Esc chiude

help-hint-navigation-orbit-the-camera = Orbita la camera
help-hint-navigation-pan-the-camera = Pan della camera
help-hint-navigation-pan-the-camera-2 = Pan della camera
help-hint-navigation-zoom-toward-the-pointer = Zoom verso il puntatore
help-hint-navigation-recenter-on-the-surface = Ricentra sulla superficie
help-hint-navigation-recenter-on-the-surface-when-enabled = Ricentra se attivo
help-hint-navigation-open-the-layer-or-scene-menu-when-stationary = Apri il menu livello/scena da fermo
help-hint-tools-open-a-file = Apri un file
help-hint-tools-open-cut-view = Apri vista in sezione
help-hint-tools-arm-the-ruler = Attiva il righello
help-hint-tools-arm-thickness = Attiva spessore
help-hint-tools-open-align = Apri allineamento
help-hint-tools-open-mesh-editing = Apri editing delle mesh
help-hint-mesh-editing-select-a-face = Seleziona una faccia
help-hint-mesh-editing-unmark-a-face-or-screen-selection = Deseleziona faccia o selezione
help-hint-mesh-editing-select-faces-in-a-screen-rectangle = Seleziona facce in un rettangolo
help-hint-mesh-editing-draw-a-freehand-selection-outline = Disegna un contorno libero
help-hint-mesh-editing-close-and-apply-a-lasso-outline = Chiudi e applica il lazo
help-hint-mesh-editing-cancel-the-active-lasso-outline = Annulla il lazo attivo
help-hint-mesh-editing-select-all-visible-faces = Seleziona tutte le facce visibili
help-hint-mesh-editing-delete-selected-faces = Elimina le facce selezionate
help-hint-mesh-editing-undo-the-last-mesh-edit = Annulla l’ultima modifica
help-hint-mesh-editing-redo-the-last-mesh-edit = Ripeti l’ultima modifica
help-hint-sculpt-choose-add-remove = Scegli aggiungi/rimuovi
help-hint-sculpt-choose-smooth = Scegli leviga
help-hint-sculpt-sculpt-under-the-brush = Scolpisci sotto il pennello
help-hint-sculpt-remove-or-strengthen-the-active-brush-mode = Rimuovi o rafforza la modalità attiva
help-hint-sculpt-gentle-relax = Tieni premuti Ctrl/⌘+Shift durante il trascinamento per attenuare i piccoli dettagli della superficie.
help-hint-sculpt-change-brush-size = Cambia la misura del pennello
help-hint-sculpt-change-brush-intensity = Cambia la forza del pennello
help-hint-align-measure-place-an-alignment-point-or-measurement-point = Piazza un punto di allineamento o misura
help-hint-align-measure-end-a-ruler-on-a-ruler-line = Dopo il primo punto, termina il righello su una linea di misura; l’estremo scorre lungo la linea
help-hint-align-measure-switch-between-any-angle-and-90 = Passa da angolo libero a 90° rispetto alla linea
help-hint-align-measure-rotate-a-scan-in-align-s-manual-mode = Ruota una scansione in manuale
help-hint-align-measure-erase-an-align-exclusion-region = Cancella una zona di esclusione
help-hint-align-measure-change-align-exclusion-brush-size = Cambia la misura del pennello di esclusione
help-hint-align-measure-undo-the-last-alignment-point-when-stationary = Annulla l’ultimo punto da fermo
help-hint-align-measure-clear-measurements-when-stationary = Pulisci le misure da fermo
help-hint-align-measure-close-the-active-measurement-tool = Chiudi lo strumento di misura
help-hint-cut-view-plant-or-move-the-cut-disc = Pianta o sposta il disco
help-hint-cut-view-change-disc-size = Cambia la misura del disco
help-hint-cut-view-zoom-the-section-view = Zoom della vista in sezione
help-hint-cut-view-flip-the-kept-half-while-planted = Ribalta la metà tenuta
help-hint-cut-view-unplant-the-disc-or-close-cut-view = Stacca il disco o chiudi la vista
help-hint-layers-preview-hide-the-layer-under-the-pointer = Nascondi il livello sotto il puntatore
help-hint-layers-preview-restore-the-last-hidden-layer = Ripristina l’ultimo livello nascosto
help-hint-layers-preview-toggle-layer-translucency = Alterna la traslucenza
help-hint-layers-preview-orbit-the-preview-model = Orbita il modello
help-hint-layers-preview-zoom-the-preview-model = Zoom del modello
help-hint-layers-preview-frame-the-preview-model = Inquadra il modello
help-hint-layers-preview-toggle-preview-wireframe = Alterna il wireframe

## Toolbar, empty state.

toolbar-open-label = Apri
toolbar-open-hint = Apri file 3D ({ $shortcut })
dialog-filter-3d-files = File 3D
toolbar-recent-hint = File recenti
toolbar-add-label = Aggiungi
toolbar-add-hint = Aggiungi file alla scena
toolbar-cut-label = Vista in sezione
toolbar-cut-hint = Seziona il modello su un piano ({ $shortcut })
toolbar-cut-unavailable = La sezione vuole un livello visibile
cut-blocked-by-edit = Termina la modifica della mesh prima di aprire la sezione
toolbar-ruler-label = Righello
toolbar-ruler-hint = Misura una distanza: due punti sul modello ({ $shortcut })
toolbar-thickness-label = Spessore
toolbar-thickness-hint = Sonda lo spessore: un punto sul guscio ({ $shortcut })
toolbar-measure-needs-layer = Misurare vuole un livello visibile
toolbar-align-label = Allinea
toolbar-align-hint = Unisci due scansioni: un punto per una ({ $shortcut })
toolbar-edit-label = Modifica
toolbar-edit-open = Editing delle mesh aperto
toolbar-edit-hint = Editing delle mesh: selezione e scultura ({ $shortcut })
toolbar-settings-label = Impostazioni
toolbar-settings-hint = Apri le preferenze

empty-open-file = Apri un file 3D
empty-formats-hint = STL · PLY · OBJ · GLB · OFF — o trascina i file qui

## Loading and export.

load-queued = { $count ->
    [one] { $count } livello in coda
   *[other] { $count } livelli in coda
}
load-opening = { $count ->
    [one] Apertura di { $count } file…
   *[other] Apertura di { $count } file…
}
load-adding = { $count ->
    [one] Aggiunta di { $count } file…
   *[other] Aggiunta di { $count } file…
}
load-open-failed-start = Apertura fallita: loader non partito
load-add-failed-start = Aggiunta fallita: loader non partito
load-loader-failed-summary = Il loader di scena non si è avviato.
load-file-too-large = Il file è di { $size } GiB, oltre i { $limit } GiB letti in un colpo solo
load-memory-budget-exceeded = La scena attuale e questi file richiedono circa { $size } GiB; il limite di importazione è { $limit } GiB. Chiudi alcuni livelli o carica meno file.
load-memory-needs-larger-computer = Per aprirlo servono circa { $size } GiB di memoria e su questo computer il visualizzatore può usarne { $limit } GiB. Un computer con almeno { $memory } GB di memoria può aprirlo. Oppure chiudi alcuni livelli e carica meno file.
load-action-failed-open = Apertura fallita: { $detail }
load-action-failed-add = Aggiunta fallita: { $detail }
load-superseded-parked-open = Un’apertura più recente è in attesa: rispondi prima al suo avviso

export-nothing-visible = Niente di visibile da salvare
export-unsupported-format = Formato di uscita non supportato
export-scene-saved = Scena salvata: { $path }
export-scene-saved-unmerged = Scena salvata (texture non fuse): { $path }
export-scene-failed-title = Salvataggio scena fallito
export-scene-failed-summary = Salvataggio scena fallito: { $detail }
export-layers-saved = { $written ->
    [one] Salvato { $written } livello in { $dir }
   *[other] Salvati { $written } livelli in { $dir }
}
export-layers-saved-failed = { $written ->
    [one] Salvato { $written } livello in { $dir }
   *[other] Salvati { $written } livelli in { $dir }
}; { $failed ->
    [one] { $failed } non scritto
   *[other] { $failed } non scritti
}
export-layers-saved-renamed = { $written ->
    [one] Salvato { $written } livello in { $dir }
   *[other] Salvati { $written } livelli in { $dir }
}; { $renamed ->
    [one] { $renamed } file rinominato per tenere l’esistente
   *[other] { $renamed } file rinominati per tenere l’esistente
}
export-layers-saved-failed-renamed = { $written ->
    [one] Salvato { $written } livello in { $dir }
   *[other] Salvati { $written } livelli in { $dir }
}; { $failed ->
    [one] { $failed } non scritto
   *[other] { $failed } non scritti
}; { $renamed ->
    [one] { $renamed } file rinominato per tenere l’esistente
   *[other] { $renamed } file rinominati per tenere l’esistente
}
mesh-exported-aligned = { $name } esportato in posizione allineata come { $format }: { $path }
mesh-exported-aligned-warnings = { $name } esportato in posizione allineata come { $format } (avvisi: { $warnings }): { $path }
mesh-exported-unmoved = { $name } esportato (non spostato) come { $format }: { $path }
mesh-exported-unmoved-warnings = { $name } esportato (non spostato) come { $format } (avvisi: { $warnings }): { $path }
mesh-warning-vertex-colors = colori dei vertici non inclusi
mesh-warning-uvs = UV non inclusi
mesh-warning-texture-image = immagine texture non inclusa
mesh-warning-vertex-alpha = l’alfa dei vertici non è stata scritta
mesh-export-warnings = Avvisi di esportazione: { $warnings }
mesh-export-failed-title = Esportazione livello fallita
mesh-export-failed-summary = Esportazione livello fallita: { $detail }

## Repair card and toasts.

repair-title = Riparazione delle mesh
repair-clean-headline = Niente da riparare — mesh pulita
repair-line-welded = { $count ->
    [one] Saldato { $grouped } vertice duplicato
   *[other] Saldati { $grouped } vertici duplicati
}
repair-line-slivers = { $count ->
    [one] Rimossa { $grouped } faccia degenere
   *[other] Rimosse { $grouped } facce degeneri
}
repair-line-duplicate-faces = { $count ->
    [one] Rimossa { $grouped } faccia duplicata
   *[other] Rimosse { $grouped } facce duplicate
}
repair-line-nonmanifold = { $count ->
    [one] Sistemato { $grouped } spigolo non-manifold
   *[other] Sistemati { $grouped } spigoli non-manifold
}
repair-line-bowtie = { $count ->
    [one] Diviso { $grouped } vertice bowtie
   *[other] Divisi { $grouped } vertici bowtie
}
repair-line-reoriented = { $count ->
    [one] Riorientato { $grouped } triangolo
   *[other] Riorientati { $grouped } triangoli
}
repair-line-flipped = { $count ->
    [one] Ribaltata { $grouped } parte rovesciata
   *[other] Ribaltate { $grouped } parti rovesciate
}
repair-line-debris = { $count ->
    [one] Rimosso { $grouped } detrito
   *[other] Rimossi { $grouped } detriti
}
repair-line-pinholes = { $count ->
    [one] Chiuso { $grouped } micro-foro
   *[other] Chiusi { $grouped } micro-fori
}
repair-line-unused = { $count ->
    [one] Rimosso { $grouped } vertice inutile
   *[other] Rimossi { $grouped } vertici inutili
}
repair-open-rims = { $count ->
    [one] { $grouped } bordo aperto (confine scansione)
   *[other] { $grouped } bordi aperti (confine scansione)
}
repair-skipped-rims = { $count ->
    [one] { $grouped } bordo non riempito (non semplice)
   *[other] { $grouped } bordi non riempiti (non semplici)
}
repair-copy-title = Report riparazione — { $layer }
repair-copy-before = Prima: { $vertices } vertici, { $triangles } triangoli
repair-copy-after = Dopo: { $vertices } vertici, { $triangles } triangoli
repair-copy-welded = Vertici duplicati saldati
repair-copy-slivers = Facce degeneri rimosse
repair-copy-duplicate-faces = Facce duplicate rimosse
repair-copy-nonmanifold = Spigoli non-manifold sistemati
repair-copy-bowtie = Vertici bowtie divisi
repair-copy-reoriented = Triangoli riorientati
repair-copy-flipped = Parti rovesciate ribaltate
repair-copy-debris = Detriti rimossi
repair-copy-debris-faces = Facce di detriti rimosse
repair-copy-pinholes = Micro-fori chiusi
repair-copy-unused = Vertici inutili rimossi
repair-copy-open-rims = Bordi aperti rimasti (confine scansione)
repair-copy-skipped-rims = Bordi saltati (non semplici)
repair-toast-welded = { $count ->
    [one] saldato { $count } vertice
   *[other] saldati { $count } vertici
}
repair-toast-slivers = { $count ->
    [one] rimossa { $count } faccia degenere
   *[other] rimosse { $count } facce degeneri
}
repair-toast-duplicate-faces = { $count ->
    [one] { $count } faccia duplicata
   *[other] { $count } facce duplicate
}
repair-toast-nonmanifold = { $count ->
    [one] sistemato { $count } spigolo non-manifold
   *[other] sistemati { $count } spigoli non-manifold
}
repair-toast-bowtie = { $count ->
    [one] diviso { $count } bowtie
   *[other] divisi { $count } bowtie
}
repair-toast-reoriented = { $count ->
    [one] riorientato { $count } triangolo
   *[other] riorientati { $count } triangoli
}
repair-toast-flipped = { $count ->
    [one] ribaltata { $count } parte rovesciata
   *[other] ribaltate { $count } parti rovesciate
}
repair-toast-debris = { $count ->
    [one] rimosso { $count } detrito
   *[other] rimossi { $count } detriti
}
repair-toast-pinholes = { $count ->
    [one] chiuso { $count } micro-foro
   *[other] chiusi { $count } micro-fori
}
repair-toast-unused = { $count ->
    [one] rimosso { $count } vertice inutile
   *[other] rimossi { $count } vertici inutili
}
repair-toast-skipped = { $count ->
    [one] { $count } bordo saltato (non semplice)
   *[other] { $count } bordi saltati (non semplici)
}
repair-toast-done = Riparato { $layer }: { $parts }
repair-toast-clean-rims = Mesh già pulita: { $layer }, { $count ->
    [one] { $count } bordo aperto
   *[other] { $count } bordi aperti
}
repair-toast-clean = Mesh già pulita: { $layer }
repair-edit-busy = Editing del livello in corso
repair-units-unconfirmed = Le unità di { $layer } non sono confermate, quindi la sua dimensione è sconosciuta. Conferma millimetri o metri nel menu di questo livello, poi ripara di nuovo
repair-edit-failed-title = Modifica del livello fallita
repair-edit-failed-summary = Modifica del livello fallita: { $detail }
edit-locked-status = { $status } (non annullabile: snapshot troppo grande)

## Layers overlay, layer menu, scene menu.

layers-title = Livelli
layers-count = { $count ->
    [one] { $count } livello
   *[other] { $count } livelli
}
layers-row-hide = Nascondi livello
layers-row-show = Mostra livello
layers-row-opacity = Opacità del livello
layers-row-remove = Rimuovi livello

layer-menu-next-tint = Tinta successiva
layer-menu-hide-colors = Nascondi i colori della scansione
layer-menu-show-colors = Mostra i colori della scansione
layer-menu-disable-texture = Disattiva texture
layer-menu-show-texture = Mostra texture
layer-menu-mesh-editing = Editing delle mesh
layer-menu-split-bridge = Dividi il bridge…
layer-menu-repair = Riparazione delle mesh
layer-menu-flip-normals = Inverti le normali
layer-menu-export = Esporta livello…
layer-menu-hide-wireframe = Nascondi wireframe
layer-menu-show-wireframe = Wireframe sopra
layer-menu-remove = Rimuovi livello

scene-menu-title = Scena
scene-menu-save = Salva scena come…
scene-menu-save-each = Salva ogni livello…
scene-menu-reset = Resetta le posizioni
scene-menu-fit = Inquadra la vista

## Mesh editor palette.

meshedit-tab-edit = Editing delle mesh
meshedit-tab-sculpt = Scultura
meshedit-cancel-session = Annulla la sessione (modifiche scartate)
meshedit-section-selection = Selezione
meshedit-section-edit-selection = Modifica selezione
meshedit-section-close-holes = Chiudi i buchi
meshedit-section-sculpt = Scultura
meshedit-cell-lasso = Lazo
meshedit-cell-lasso-hint = Contorno libero: clic piazza punti, doppio clic chiude · Shift deseleziona
meshedit-cell-object = Oggetto
meshedit-cell-object-hint = Clic su un oggetto intero di un STL composto da più parti · Shift deseleziona
meshedit-cell-surface = Superficie
meshedit-cell-surface-hint = Marca solo la superficie frontale visibile
meshedit-cell-through = Attraverso
meshedit-cell-through-hint = Marca attraverso la mesh, anche i dorsi nascosti
meshedit-cell-all = Tutto
meshedit-cell-all-hint = Marca tutte le facce (Ctrl+A)
meshedit-cell-none = Niente
meshedit-cell-none-hint = Pulisci la marcatura
meshedit-cell-invert = Inverti
meshedit-cell-invert-hint = Scambia marcate e non marcate
meshedit-cell-delete = Elimina
meshedit-cell-delete-hint = Elimina le facce marcate
meshedit-cell-crop = Ritaglia
meshedit-cell-crop-hint = Tieni solo l’area marcata, rimuovi il resto
meshedit-cell-cut = Taglia
meshedit-cell-cut-hint = Sposta le facce in una nuova mesh — l’originale resta
meshedit-cell-separate = Separa
meshedit-cell-separate-hint = Dividi la zona in una mesh per parte connessa
meshedit-cell-close-holes = Chiudi i buchi
meshedit-cell-close-holes-hint = Chiudi i buchi solo con le facce vicine marcate. I bordi della scansione restano aperti.
meshedit-sculpt-addremove = Aggiungi / Rimuovi
meshedit-sculpt-addremove-hint = Aggiungi materiale trascinando; Shift scava. Ctrl/⌘+Shift attenua i piccoli dettagli della superficie. Shift+rotella ridimensiona, Ctrl+rotella cambia forza. Tasto: 1.
meshedit-sculpt-smooth = Leviga
meshedit-sculpt-smooth-hint = Rilassa trascinando; Shift rafforza la levigatura. Shift+rotella ridimensiona, Ctrl+rotella cambia forza. Tasto: 2.
meshedit-section-sculpt-tip = Punta
meshedit-sculpt-tip-ball = Sfera
meshedit-sculpt-tip-ball-hint = Impronta rotonda: massima al centro e sfumata verso il bordo.
meshedit-sculpt-tip-knife = Lama
meshedit-sculpt-tip-knife-hint = Lama stretta che si allarga trasversalmente al tratto.
meshedit-sculpt-tip-cylinder = Cilindro
meshedit-sculpt-tip-cylinder-hint = Impronta piatta con bordo morbido, per livellare una faccia.

meshedit-slider-size = Misura
meshedit-slider-size-hint = Misura del pennello (Shift + rotella)
meshedit-slider-force = Forza
meshedit-slider-force-hint = Forza del pennello (Ctrl + rotella)
meshedit-limit-value = Perimetro massimo
meshedit-limit-label = limite
meshedit-limit-checkbox-hint = Limita la riparazione ai bordi con perimetro fino a questo valore
meshedit-limit-drag-hint = Disattivato chiude ogni buco sicuro nella zona; il bordo resta aperto
meshedit-status-unsaved = Modifiche non salvate
meshedit-status-unsaved-hint = Da confermare: Fine applica, Annulla scarta
meshedit-status-hint-sculpt = Trascina per scolpire · DX orbita
meshedit-status-hint-object = Clic su un oggetto per selezionarlo tutto · Shift deseleziona
meshedit-status-hint-lasso = Clic profila · doppio clic chiude · Shift deseleziona
meshedit-status-hint-default = Trascina un riquadro · Shift deseleziona · Canc elimina
meshedit-session-undo = Annulla
meshedit-session-undo-hint = Annulla l’ultima modifica (Ctrl+Z)
meshedit-session-redo = Ripeti
meshedit-session-redo-hint = Ripeti la modifica annullata (Ctrl+Y)
meshedit-session-cancel = Annulla
meshedit-session-cancel-hint = Scarta tutte le modifiche della sessione
meshedit-session-done = Fine
meshedit-session-done-hint = Applica e chiudi l’editor

## Align Scans window.

align-tab-auto = Auto
align-tab-manual = Manuale
align-constraint-free = Libero
align-constraint-free-hint = Trascina la scansione ovunque
align-constraint-z = Verticale
align-constraint-z-hint = Trascina solo in verticale
align-constraint-xy = Piano
align-constraint-xy-hint = Trascina solo in orizzontale
align-manual-drag-hint = Trascina una scansione per spostarla · Ctrl+trascina la ruota attorno al suo centro seguendo il cursore; al bordo la fa rollare
align-undo = Annulla
align-undo-hint = Un passo indietro
align-redo = Ripeti
align-redo-hint = Un passo avanti
align-prompt-moving = Clicca la scansione mobile
align-prompt-other = Stesso punto, altra scansione
align-prompt-alternate = Clicca punti corrispondenti
align-prompt-hint = Clic alternati nelle stesse posizioni delle due mesh
align-prompt-drag = Trascina una scansione
align-prompt-more = Ancora una coppia
align-orient-any = Libera
align-orient-facing = Opposta
align-orient-same = Uguale
align-prompt-placed = { $count ->
    [one] { $count } freccia piazzata
   *[other] { $count } frecce piazzate
}
align-back = Indietro
align-back-hint = Annulla una freccia — clic destro uguale
align-clear = Pulisci
align-clear-hint = Butta le frecce e riscegli due scansioni — restano dove sono
align-fit-perform = Allinea
align-fit-perform-hint = Porta la mesh sulle frecce — almeno due frecce
align-fit-refine = Matching preciso
align-fit-refine-hint = Affina la posa approssimativa attuale sulle superfici corrispondenti vicine. Posiziona prima i punti in modo approssimativo, oppure salta quel passo se le scansioni sono già vicine. Controlla il risultato prima di accettarlo
align-max-influence = Influenza max
align-max-influence-hint = Sulla mappa di deviazione viene misurata solo la superficie entro questa distanza dalla scansione fissa. Un valore alto può peggiorare il risultato
align-orientation-match = L’orientamento deve coincidere
align-orientation-inverted = L’orientamento deve coincidere invertito
align-orientation-ignored = Orientamento ignorato
align-orientation-either-hint = Accetta entrambi i versi. Il calcolo spesso è molto più lungo
align-exclude = Escludi
align-exclude-hint = Dipingi la superficie da ignorare
align-commit-cancel = Annulla
align-commit-cancel-hint-moved = Rimette tutto e chiudi — Ctrl+Z riporta l’allineamento
align-commit-cancel-hint-clean = Chiudi senza cambiare niente
align-commit-done = Fine
align-commit-done-hint = Tieni l’allineamento e chiudi — esporta per scrivere

## Deviation map.

align-map-heatmap = Mappa di calore
align-map-heatmap-hint = Colora una scansione per distanza dall’altra
align-map-requires-refine = Esegui prima Matching preciso
align-map-max = max
align-map-min = min
align-map-not-measured = non misurato
align-map-not-measured-hint = Nessuna superficie dell’altra scansione a portata di questi vertici. Dente o bridge su una sola scansione: normale, non un errore — niente da misurare.

## Align roles, brush, mask commands, align status lines.

align-pair-decided = { $moving } → { $fixed }
align-pair-guessed = { $moving } → { $fixed } (ipotesi)
align-pair-hint-decided = { $moving } si muove, { $fixed } resta
align-pair-hint-guessed = Niente clic, ipotesi per ordine di apertura. Il primo clic decide: { $moving } si muove, { $fixed } resta
align-pair-swap = Scambia
align-pair-swap-hint = Adatta al contrario — le frecce seguono

align-brush-title = Pennello
align-brush-close = Chiudi il pennello — i segni vengono mantenuti
align-brush-mesh-selection = Selezione mesh
align-brush-moving = Mobile
align-brush-fixed = Fissa
align-brush-both = Entrambi
align-brush-both-hint = Disegna e applica su entrambe le scansioni — la superficie sotto il cursore riceve il tratto
align-brush-size = Dimensione
align-brush-inverse = Cancella
align-brush-inverse-hint = Un trascinamento cancella invece di marcare. Shift inverte di nuovo
align-brush-auto-radius = Raggio auto
align-brush-auto-radius-hint = Raggio tenuto a ogni capo freccia
align-brush-size-status = Pennello { $size } mm
align-status-no-summary = Nessuna superficie comparabile

align-mask-fit-everywhere = Ovunque
align-mask-fit-everywhere-hint = Pulisci ogni marcatura
align-mask-fit-everywhere-report =
    Marcature pulite
    matching su tutta la scansione
align-mask-fit-everywhere-report-one = { $name }: marcature cancellate
align-mask-fit-nowhere = Nessuno
align-mask-fit-nowhere-hint = Marca tutta la mesh — matching senza effetto
align-mask-fit-nowhere-report =
    Mesh intera marcata
    matching senza effetto
align-mask-fit-nowhere-report-one = { $name }: scansione intera esclusa dal matching
align-mask-invert = Inverti
align-mask-invert-hint = Marca le non marcate e viceversa
align-mask-invert-report = Marcature invertite
align-mask-invert-report-one = { $name }: marcature invertite
align-mask-automatic = Auto
align-mask-automatic-hint = Adatta solo su una piccola zona a ogni capo
align-mask-automatic-report = Matching ai capi freccia
align-mask-automatic-report-one = { $name }: matching solo attorno alle punte delle frecce
align-mask-automatic-empty =
    Matching ovunque
    la regione copriva l’intera scansione, quindi nulla è stato escluso

align-status-half-dropped = Freccia a metà scartata
align-status-turned = Coppia girata
align-status-cleared = Coppia pulita
align-status-two-scans = Due scansioni in vista — un punto per una
align-status-no-surface =
    Nessuna superficie lì
    Una nuvola di punti non ha superficie da accoppiare
align-status-moved = Punto spostato
align-status-wrong-scan =
    Terza scansione
    Questa scansione non è della coppia — Pulisci e ricomincia
align-status-one-scan = Una delle scansioni
align-status-place-first =
    Prima clicca entrambe
    Prima un punto per scansione
align-status-scaled =
    Scansione scalata
    Questa scansione ha una posa scalata, non allineabile
align-status-pose-refused =
    Scansione non disponibile
    Adattamento finito, ma la sua scansione non c’è più
align-status-worker-unavailable =
    Allineamento interrotto
    Il worker di allineamento si è fermato — riavvia lo strumento
align-fit-busy = Un adattamento è già in corso — la finestra si sblocca al termine
align-status-measure-dropped =
    Misura scartata
    il pennello ha i colori
align-status-measure-unavailable =
    Misura non applicata
    la scansione è cambiata; esegui di nuovo Matching preciso
align-status-map-elsewhere =
    Mappa di calore rimossa
    Mappa di calore rimossa: qui la posa può cambiare — riesegui Matching preciso per riaverla

## Align result status lines.

align-status-measured = Mappa di calore aggiornata
align-status-aligned-points = Allineato sui punti
align-status-aligned =
    Allineato sui punti
    esegui Matching preciso per posare le superfici.
align-status-refined = Matching preciso pronto
align-status-remeasure =
    { $reason }
    rilancia Matching preciso per misurare
align-status-settings-changed = Impostazioni di matching cambiate
align-status-visibility-changed = Visibilità di una scansione selezionata modificata
align-drag-moving = Spostamento di { $name } a mano
align-drag-unrecorded =
    Fuori cronologia
    Spostato a mano, ma questo passo non è entrato nella cronologia — Ctrl+Z non lo annullerà
align-drag-moved =
    { $name }: spostamento di { $moved } mm a mano
    (Ctrl+Z annulla)
align-status-moved-hand = Spostato a mano
align-status-scan-changed = La scansione è cambiata
align-status-hidden =
    Livello nascosto
    { $name }. Mostralo per allineare su di esso
align-status-markings-changed = Marcature cambiate
align-status-place-arrow-first =
    Piazza una freccia
    Piazza almeno una freccia prima di marcare

## Unsaved-work guards and error dialog buttons.

guard-replace-title = Editing in corso
guard-replace-headline-session = Non salvato: { $layer }
guard-replace-headline-one = 1 livello non salvato
guard-replace-headline-many = { $count } livelli non salvati
guard-replace-detail =
    Le modifiche andranno perse.
    Aprire una scena chiude la sessione e scarta il non salvato.
guard-replace-destructive = Scarta e apri
guard-remove-headline = Non salvato: { $layer }
guard-remove-detail =
    Le sue modifiche andranno perse.
    Rimuovere il livello scarta il non salvato.
guard-remove-destructive = Scarta e rimuovi
guard-save = Salva…
guard-cancel = Annulla

error-retry-graphics = Riprova
error-close = Chiudi
error-details = Dettagli dell’errore
error-copy-details = Copia dettagli

about-website = Sito web
about-source = Sorgenti
about-licenses = Licenze di terze parti
about-license-kind = Licenza Apache 2.0
about-graphics = Grafica: { $adapter }

## Mesh-edit operations, undo/redo, sculpt, measure, cut ruler, scene menu.

edit-select-faces-first = Seleziona prima le facce della mesh
edit-no-changes = Niente cambiato: { $layer }
edit-apply-failed-title = Modifica della selezione fallita
edit-apply-failed-summary = Modifica della selezione fallita: { $detail }
edit-selected-faces = { $faces ->
    [one] { $faces } faccia selezionata
   *[other] { $faces } facce selezionate
}
edit-selected-faces-across = { $faces ->
    [one] { $faces } faccia selezionata su { $layers } livelli
   *[other] { $faces } facce selezionate su { $layers } livelli
}

holes-nothing = Niente da chiudere: { $layer }
holes-partial = { $segments }, niente chiuso: { $layer }
holes-closed = { $filled ->
    [one] Chiuso { $filled } buco
   *[other] Chiusi { $filled } buchi
}
holes-closed-detail = { $closed }: { $layer }
holes-closed-segments = { $closed } ({ $segments }): { $layer }
holes-seg-healed = { $n ->
    [one] Rimarginata { $n } tacca
   *[other] Rimarginate { $n } tacche
}
holes-seg-border = bordo scansione tenuto aperto
holes-seg-oversize-limit = { $n ->
    [one] { $n } buco oltre il limite di { $limit } mm
   *[other] { $n } buchi oltre il limite di { $limit } mm
}
holes-seg-oversize = { $n ->
    [one] { $n } buco troppo grande
   *[other] { $n } buchi troppo grandi
}
holes-seg-damaged = { $n ->
    [one] Saltato { $n } bordo danneggiato
   *[other] Saltati { $n } bordi danneggiati
}
holes-seg-partial = { $n ->
    [one] { $n } buco solo in parte nella selezione
   *[other] { $n } buchi solo in parte nella selezione
}
batchedit-delete = Selezione eliminata
batchedit-crop = Ritaglio alla selezione
batchedit-cut = Selezione tagliata in nuovo livello
batchedit-separate = Selezione separata
batchedit-invert = Normali invertite
batch-close-holes = Buchi interni chiusi
batch-delete = Selezione eliminata
batch-crop = Ritaglio alla selezione
batch-cut = Selezione tagliata
batch-separate = Selezione separata
batch-edited = Selezione modificata
batchedit-edited = Livello modificato
edit-applied-status = { $action }: { $layer }
batchedit-status = { $label } su { $n ->
    [one] { $n } livello visibile
   *[other] { $n } livelli visibili
}

select-covers-all = La selezione copre già tutta la mesh: { $layer }
select-covers-remove = La selezione copre tutto — meglio rimuovere il livello: { $layer }
select-splits = La selezione si divide in { $parts } parti — affina la selezione: { $layer }
select-texture-budget = Separare in { $parts } parti copierebbe la texture oltre il limite di memoria — affina la selezione: { $layer }
select-faces-cannot = Facce non selezionabili: { $layer }

undo-nothing = Niente da annullare
redo-nothing = Niente da ripetere
undo-undid = Modifica annullata: { $layer }
undo-unavailable = Annulla non disponibile — la scena è cambiata: { $layer }
redo-redid = Modifica ripetuta: { $layer }
redo-unavailable = Ripeti non disponibile — la scena è cambiata: { $layer }

sculpt-armed-addremove = Aggiungi/Rimuovi: trascina per costruire, Shift scava; Ctrl/⌘+Shift attenua i piccoli dettagli
sculpt-armed-smooth = Leviga: trascina per rilassare, Shift rafforza
sculpt-off = Scultura disattivata
sculpt-applied-undo = Scultura applicata (Ctrl+Z annulla)
sculpt-applied-locked = Scultura applicata (non annullabile: snapshot troppo grande)
sculpt-failed-title = Scultura non riuscita
sculpt-failed = Questo livello non si scolpisce: { $detail }
sculpt-worker-stopped = Worker di scultura fermo: { $detail }
sculpt-preparing = Preparazione della scultura…
sculpt-nonuniform-scale = La scultura richiede una mesh con scala uniforme
sculpt-failure-worker-panicked = Worker di scultura in crash: { $detail }
sculpt-failure-spawn = Impossibile avviare il worker di scultura: { $detail }
sculpt-failure-kernel-pool = Impossibile creare il pool di kernel di scultura: { $detail }
sculpt-failure-missing-undo-baseline = Il tratto di scultura non ha una base di annullamento
sculpt-failure-shadow-poisoned = Il lock dell’ombra di scultura è avvelenato
sculpt-failure-shadow-shape = L’ombra della scultura non corrisponde più alla mesh attiva
sculpt-failure-invalid-vertex-index = Il worker di scultura ha restituito un indice di vertice non valido
sculpt-failure-worker-state-poisoned = Lo stato del worker di scultura è corrotto — riavvia Scultura
sculpt-failure-vertex-count-changed = Il risultato di scultura ha modificato il numero di vertici
sculpt-failure-topology-rebuild = Ricostruzione della topologia di scultura non riuscita: { $detail }
sculpt-worker-unavailable = Scultura non disponibile
sculpt-input-overflow = Tratto di scultura annullato: troppe modifiche rapide al pennello. Ripeti il tratto.
sculpt-finishing = Finitura del tratto…
sculpt-finishing-history = Finitura della scultura prima della modifica alla cronologia…
sculpt-lasso-armed = Lazo armato: clic o trascina profila; Invio, doppio clic o clic sul punto di partenza chiude
sculpt-lasso-off = Lazo disarmato
sculpt-object-on = Scegli oggetto: clic per selezionare tutto l’oggetto
sculpt-object-off = Scegli oggetto disattivato
sculpt-selection-cleared = Selezione pulita
sculpt-through-on = Selezione attraverso
sculpt-through-off = Selezione di superficie

## Session close-outs and layer shortcuts.

session-applied = Sessione applicata
session-reverted = Sessione scartata
edit-session-busy = Finisci o annulla prima la sessione
layers-none-hidden = Nessun livello nascosto da tirare su
layer-opaque-again = Opaco di nuovo: { $label }
layer-translucent = Traslucido: { $label } (Shift+clic centrale ripristina)
layer-restored = Mostrato di nuovo: { $label }
layer-hidden = Nascosto: { $label } (Shift+Ctrl+clic centrale ripristina)
layer-unnamed = livello { $n }
layer-removed = Livello rimosso: { $label }
layer-face-selection = Selezione facce: { $label }

measure-distance = Distanza: { $len }
measure-perpendicular = Perpendicolare: { $len }
measure-to-line = Fino alla linea: { $len }, angolo { $angle }
measure-line-angle = Estremo su una linea
measure-line-angle-free = Angolo libero
measure-line-angle-right = 90°
measure-line-angle-hint = Come un righello incontra la linea di misura di un altro. Con angolo libero l’estremo va dove si fa clic sulla linea e l’angolo viene mostrato; a 90° è il piede della perpendicolare.
measure-line-angle-shift = cambia finché è premuto
measure-thickness = Spessore parete: { $len }
measure-open-wall = Superficie aperta: nessuna parete opposta nella normale
measure-open-no-opposite-wall = aperto: nessuna parete opposta
measure-cannot-probe = Qui non si misura: geometria degenere
measure-cleared = Misure pulite

cut-lines = Linee
section-panel-title = Sezione
cut-mesh = Mesh
cut-dist = Dist
cut-dist-hint = Distanza: clic su due punti
cut-thick = Spess
cut-thick-hint = Spessore: clic su un punto del contorno
cut-close-section = Chiudi sezione
cut-snap = Magnete
cut-snap-hint = Magnete: i clic si attaccano al contorno
cut-empty = Nessuna intersezione
cut-footer-distance = Trascina = pan · clic 2 pti = distanza · destro pulisce · rotella = zoom
cut-footer-thickness = Trascina = pan · clic contorno = spessore · destro pulisce · rotella = zoom

## Bridge split panel and align session close-outs.

bridge-panel-title = Dividi il bridge
bridge-mode-place = Piazza il disco
bridge-mode-calculating = Calcolo…
bridge-mode-ready = Pronto
bridge-mode-failed = Tentativo fallito
bridge-kerf = Taglio
bridge-disc-size = Misura del disco
bridge-cancel = Annulla
bridge-apply = Dividi il bridge
bridge-err-miss = Il disco manca il bridge. Mettilo nel connettore.
bridge-err-tangent = Il disco tocca e basta. Passa attraverso il connettore.
bridge-err-small = Diametro { $have } mm; qui servono { $need } mm.
bridge-err-limit = Questo taglio vuole un disco da { $need } mm, sopra il limite di { $max } mm.
bridge-err-no-result = Tentativo a superficie preservata, senza risultato utile. Mesh originale intatta.
bridge-err-invalid-cut = Tentativo fallito, taglio non validabile. Mesh originale intatta.
bridge-err-invalid-side = Tentativo fallito, { $side } non validabile. Mesh originale intatta.
bridge-err-gap = Tentativo fallito, gap non conservato. Mesh originale intatta.
bridge-err-empty = Il livello non ha mesh di triangoli da dividere.
bridge-err-invalid = Impostazioni disco non valide. Resetta e riprova.
bridge-err-unusable = Senza risultato utile. Mesh originale intatta.

align-session-canceled = Allineamento annullato — tutto torna indietro (Ctrl+Z lo riporta)
align-session-closed = Allineamento chiuso
align-session-closed-running = Allineamento chiuso — un adattamento era in corso ed è stato scartato, tutto come lo vedevi
align-session-kept = Allineamento tenuto — esporta la scansione per scriverlo

recent-clear = Pulisci recenti
jump-list-recent-scans = Scansioni recenti

scene-already-origin = Tutto già in posizione originale
scene-positions-reset = Posizioni resettate (Ctrl+Z annulla)

## Settings panel, bridge split, render error, tint.

settings-header = Impostazioni
settings-section-files = File ed esportazione
settings-remember-export = Ricorda la cartella di esportazione
settings-remember-export-hint = Stessa cartella dopo il riavvio
settings-section-scene = Vista e navigazione
settings-frame-on-open = Inquadra all’apertura
settings-frame-on-open-hint = Torna alla vista home quando un file sostituisce la scena
settings-double-click = Doppio clic ricentra
settings-double-click-hint = Doppio clic ricentra la camera sul punto
settings-orbit = Velocità orbitale
settings-orbit-hint = Quanto orbita trascinando col destro
settings-zoom = Velocità di zoom
settings-zoom-hint = Quanto avvicina ogni scatto di rotella
settings-scroll = Scorrimento
settings-scroll-pan = Panoramica
settings-scroll-zoom = Zoom
settings-background = Sfondo
settings-bg-gray = Grigio
settings-bg-white = Bianco
settings-bg-dark = Scuro
settings-ghost = Fantasma del lato tagliato
settings-ghost-hint = In sezione mostra il lato tolto come fantasma
settings-measurements = Misure
settings-section-appearance = Aspetto
settings-theme = Tema
settings-theme-light = Chiaro
settings-theme-dark = Scuro
settings-scale = Scala dell’interfaccia
settings-scale-hint = Scala tutto; 1,0 tiene il sistema
settings-section-mesh = Editing delle mesh
settings-remember-brush = Ricorda il pennello
settings-remember-brush-hint = Tieni misura e forza tra le sessioni
settings-section-updates = Aggiornamenti
settings-check-auto = Controlla all’avvio
settings-check-now = Controlla
settings-check-disabled-hint = Controlli disattivati dall’ambiente
settings-check-busy-hint = Un controllo è già in corso
settings-update-disabled = Disattivato dall’ambiente
settings-update-checking = Controllo…
settings-update-current = Aggiornato
settings-update-skipped = Versione saltata
settings-update-failed = Controllo fallito
settings-save-error = Preferenze non salvate. Riprovo…
settings-save-error-hint = File delle preferenze non disponibile
settings-shortcuts = Scorciatoie da tastiera
settings-shortcuts-hint = Riferimento tastiera e mouse (F1)
settings-about = Su OccluView

bridge-busy = Finisci o annulla prima la divisione
bridge-active = Divisione già attiva
bridge-target-gone = Obiettivo perso
bridge-needs-mesh = La divisione vuole una mesh di triangoli visibile
bridge-place-disc = Divisione: piazza il disco separatore
bridge-canceled-scene = Divisione annullata: scena chiusa
bridge-canceled-camera = Divisione annullata: niente camera
bridge-canceled-changed = Divisione annullata: la mesh è cambiata
bridge-canceled = Divisione annullata
bridge-calculating = Divisione: calcolo…
bridge-unavailable = Divisione non disponibile ora
bridge-preview-stale = Anteprima scaduta
bridge-not-applied = Divisione non applicata
bridge-complete = Divisione completa
bridge-complete-surface = Divisione completa (superficie; bordi naturali intatti)
bridge-complete-locked = Divisione completa (non annullabile: snapshot troppo grande)

render-failed-title = Render fallito
render-failed-summary = Il file si apre, ma il viewport non renderizza.
render-failed-status = Render fallito

tint-choose = Scegli tinta
tint-group-model = Modello
tint-group-overlays = Sovrapposizioni contrastanti
tint-color-stone-iv = Pietra IV
tint-color-baked = Cotto
tint-color-plaster = Intonaco
tint-color-sage = Salvia
tint-color-wax = Cera
tint-color-glacier = Ghiacciaio
tint-color-coral = Corallo
tint-color-mint = Menta
tint-color-lilac = Lilla
tint-color-amber = Ambra
tint-color-cobalt = Cobalto
tint-color-tangerine = Mandarino
tint-color-violet = Viola
tint-color-lime = Lime
tint-color-teal = Verde petrolio
tint-color-magenta = Magenta
tint-color-crimson = Cremisi
tint-color-slate = Ardesia

## Status tail: brush, lasso, loading, GPU, align jobs.

brush-no-mesh = Clic su un punto per mesh, poi dipingi
lasso-dropped = Lazo mollato
lasso-needs-points = Il lazo vuole almeno 3 punti
loading-scene = Caricamento scena…
gpu-failed-status = Il driver segnala un problema
gpu-retry-status = Nuovo tentativo grafico — se il problema persiste, salva il lavoro e riavvia OccluView
gpu-failed-title = Problema grafico
gpu-failed-summary = Il driver ha segnalato un problema durante il disegno. La vista può essere incompleta. Salva e riavvia se ricapita.
align-job-align = Allineo…
align-job-refine = Rifinisco…
align-job-measure = Misuro…
align-markings-dropped =
    Marcature mollate
    la superficie è cambiata da quando sono state dipinte

## Align failures and status lines.

align-fail-no-surface-fixed =
    Fissa: nessuna superficie
    La scansione fissa non ha superficie utile
align-fail-no-surface-moving =
    Mobile: nessuna superficie
    La scansione mobile non ha superficie utile
align-fail-recolor =
    Mappa scartata
    Misura scartata prima di colorare
align-fail-unobservable =
    Mappa inaffidabile
    La superficie non consente una mappa di calore affidabile
align-fail-unvalidated =
    Scansioni troppo grandi
    La corrispondenza migliore non è partita: le scansioni sono troppo grandi o la verifica ha impiegato troppo tempo
align-fail-incomplete =
    Matching incompleto
    Il matching preciso non è terminato. Eseguilo di nuovo.
align-reject-toofew =
    Servono più frecce
    Aggiungi frecce o avvicina le scansioni
align-reject-toomany =
    Troppe frecce
    Usa al massimo 128 coppie di frecce
align-reject-unpaired =
    Completa ogni freccia
    Completa entrambi i lati di ogni freccia
align-reject-degenerate-plain =
    Distribuisci meglio i punti
    Distribuisci i punti sulla superficie
align-reject-unit =
    Unità diverse
    Le scansioni usano unità diverse
align-reject-apart =
    Scansioni troppo lontane
    Controlla le frecce e avvicina le scansioni
align-reject-inconsistent =
    Frecce incoerenti
    Le frecce non concordano: controlla che ognuna colleghi lo stesso punto su entrambe le scansioni
align-reject-nonfinite =
    Punto non valido
    Il punto o la superficie selezionati non sono validi
align-status-stepped = Passo nella cronologia
align-status-moving-hand = Muovo a mano

## Occlusal contacts: right-click a scan to read where it meets its antagonist.
layer-menu-contacts = Mostra i contatti
layer-menu-hide-contacts = Nascondi i contatti

contact-title = Contatti occlusali
contact-close-hint = Chiudi la lettura e togli i segni da entrambe le scansioni
contact-against = { $subject } contro { $antagonist }
contact-unknown-layer = una scansione non più aperta

contact-mode-marks = Contatti
contact-mode-marks-hint = Dove le superfici si incontrano, colorato per profondità del contatto — il resto resta pulito, come lo lascia la carta di articolazione
contact-mode-approach = Avvicinamento
contact-mode-approach-hint = Quanto è vicina l’altra scansione ovunque, compresa la profondità del contatto

contact-load-label = rosso a
unit-um-suffix = µm
unit-mm-suffix = mm
unit-mm2-suffix = mm²
unit-inches-suffix = in
measure-not-available = n/d
sculpt-prepare-worker-stopped = Il processo di preparazione della scultura si è interrotto inaspettatamente.
contact-load-hint = La profondità a cui questa scala raggiunge il rosso. Spostarla ricolora la mappa già misurata, senza rimisurare.
contact-flatten = Un colore per contatto
contact-flatten-hint = Riduci ogni area di contatto al suo punto più profondo. Disattivato conserva la distribuzione della profondità dentro ogni segno.
# Label above the list of layers a contact reading can be measured against.
contact-antagonist-pick = Misurato contro
contact-antagonist-pick-hint = La scansione più vicina viene scelta automaticamente. Scegli un altro livello per misurarlo invece.

contact-legend-deepest = { $mm } mm nell’occlusione

contact-stats-area = Area di contatto
contact-stats-contacts = Contatti
contact-stats-deepest = Più profondo

contact-readout-gap = gioco
contact-readout-load = profondità

contact-status-measuring = Misurazione…
contact-status-measuring-hint = Le due superfici vengono lette una contro l’altra
contact-status-remeasuring = Nuova misurazione…
contact-status-remeasuring-hint = Una scansione si è spostata, quindi le distanze sono cambiate. La mappa viene riletta.
contact-status-needs-second = Una lettura dei contatti richiede una seconda scansione visibile con cui misurare
contact-status-needs-second-hint = Apri la scansione antagonista o mostrala di nuovo, poi avvia la lettura
contact-probe-none = Nessun punto di scansione sotto il puntatore; passa su un punto di una delle scansioni e premi P
contact-status-subject-unusable = La scansione di cui parla questa lettura non è misurabile al momento
contact-status-subject-unusable-hint = Mostrala di nuovo o lasciala come mesh triangolare: la lettura riprende
contact-status-antagonist-unusable = La scansione con cui si misura non è misurabile al momento
contact-status-antagonist-unusable-hint = Mostrala di nuovo o lasciala come mesh triangolare: la lettura riprende
contact-status-no-overlap = Le scansioni sono troppo distanti
contact-status-no-overlap-hint = Nulla su nessuna delle due superfici era a portata della lettura. Verifica che siano in occlusione.
contact-status-no-surface = Una delle due scansioni non ha superficie da misurare
contact-status-worker-failed = La misurazione non è stata completata
contact-status-failed-hint = Rileggi; se continua a fallire, la coppia potrebbe dover essere riparata prima.
contact-retry = Leggi di nuovo

contact-opened = Lettura dei contatti su { $label }
contact-closed = Lettura dei contatti chiusa
help-section-contacts = Contatti occlusali
help-hintline-contacts = Clic destro su un livello · Mostra i contatti · il cursore «rosso a» ricolora · Esc chiude
help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites = Leggi i contatti occlusali contro la scansione antagonista
help-hint-contacts-read-the-contact-depth-under-the-cursor = Leggi la profondità del contatto sotto il puntatore, su entrambe le arcate
help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded = Sposta la profondità in cui la scala raggiunge il rosso
help-hint-contacts-switch-between-marks-only-and-the-whole-approach = Passa tra soli segni e tutto l’avvicinamento
help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans = Chiudi la lettura e togli i segni da entrambe le scansioni
help-hint-contacts-pin-the-depth-at-the-pointer = Fissare o rilasciare la profondità di contatto nel punto sotto il puntatore
contact-legend-gap = gioco fino a { $mm } mm
contact-stats-balance = Area per lato
contact-stats-balance-hover = Area di contatto divisa dalla linea mediana: prima / dopo la linea
layer-menu-contacts-unavailable = Una lettura dei contatti richiede due mesh triangolari visibili: mostra o apri prima la scansione antagonista

contact-details = Dettagli
contact-details-hint = I numeri e la regola di un colore per contatto
contact-details-close = Nascondi dettagli

load-units-ambiguous = Unità non verificate: il formato dichiara metri mentre gli scanner esportano di solito millimetri — { $suggestion }
load-units-suggest-meters = la dimensione suggerisce metri, quindi è circa 1000 volte più piccola del dovuto
load-units-suggest-millimeters = la dimensione suggerisce numeri in millimetri, così è stato letto
load-units-unclear = la dimensione non basta; verifica con una misura nota

shell-preview-open = Apri in OccluView
shell-preview-fit-view = Adatta vista
shell-preview-wireframe = Wireframe

## Two-scene workspace and layer transfer.
workspace-scene-name = Scena { $number }
workspace-scenes = Scene
workspace-scene-new = Crea una nuova scena
workspace-two-views = Due viste
workspace-fullscreen = Mostra solo questa scena
workspace-divider = Larghezza delle scene
workspace-drop-title = Scegli una scena
workspace-drop-description = Dove aggiungere questi file?
workspace-cancel = Annulla
workspace-close = Chiudi scena
workspace-close-title = Modifiche non salvate
workspace-close-question = Salvare le modifiche in { $scenes }?
workspace-close-detail =
    Il non salvato andrà perso.
    Attendi il completamento delle modifiche in sospeso prima di salvare. Se le scarti, le scene si chiudono senza salvare.
workspace-discard-close = Scarta e chiudi
workspace-two-scene-limit = Questo spazio di lavoro supporta due scene.
layers-row-drag-hint = Fai clic per attivare il livello; trascinalo in un’altra scena per spostarlo
workspace-layer-move-new-scene = Sposta il livello in una nuova scena
workspace-layer-move-scene = Sposta il livello in { $scene }

help-workspace-switch = Cambia la scena attiva
help-workspace-drag = Sposta un livello in un’altra scena o crea una scena sul bordo sinistro o destro
help-workspace-divider = Regola la larghezza delle scene; Home ripristina larghezze uguali

workspace-wait-edit = Prima termina o annulla la modifica in entrambe le scene.
workspace-wait-load = Attendi il completamento del caricamento delle scene.
workspace-wait-gesture = Prima termina il gesto corrente del mouse.
workspace-history-order = Prima annulla le modifiche successive nell’altra scena.
workspace-history-budget = Lo spazio nella cronologia di annullamento non basta per questa operazione.
workspace-stale-target = La scena o il livello non è più disponibile.
workspace-close-dialog = Prima chiudi la finestra di dialogo aperta.
workspace-import-cancelled = Le importazioni in attesa sono state annullate alla chiusura della scena.

## Align fit outcome messages.
align-fit-outdated =
    Scansioni modificate
    Le scansioni sono cambiate durante il matching
    ripetilo
align-fit-unsure =
    Il matching è incerto
    controllalo sulla mappa di calore
align-input-nonfinite =
    Input non valido
    Valore numerico non valido: { $field } alla posizione { $index }.

layer-units-unverified = Unità non confermate
layer-units-use-mm = Conferma millimetri (mantieni scala)
layer-units-use-meters = Conferma metri (scala ×1000)
layer-units-confirmed = Unità del livello confermate. Annulla ripristina l’interpretazione precedente.
measure-units-unverified = Unità non confermate: controlla il livello contrassegnato prima di utilizzare le misure.
layer-units-source-scope = Si applica a tutte le parti di questa sorgente nella scena attuale. Le altre scene mantengono le proprie scelte di unità.
load-units-multiple = Le unità di più livelli non sono confermate. Controlla il menu di ogni livello contrassegnato.
load-material-color-ignored = Il colore del materiale OBJ non viene mostrato; la scansione mantiene i propri colori

## Startup notices, transfer and export diagnostics.

startup-failure-heading = Errore di avvio
startup-fatal-title = OccluView non è riuscito ad avviarsi
startup-fatal-heading = OccluView non è riuscito a continuare.
startup-fatal-report-saved = È stato salvato un rapporto di arresto in:
startup-fatal-report-none = Non è stato possibile scrivere alcun rapporto di arresto.
startup-diagnostics-title = Diagnostica grafica di OccluView
startup-diagnostics-saved = La diagnostica grafica è stata salvata come:
startup-diagnostics-none = Non è stato possibile scrivere alcun rapporto di diagnostica.
startup-diagnostic-report-label = Rapporto di diagnostica:
startup-native-path-peer-unsupported = La copia di OccluView in esecuzione non può accettare percorsi di file nativi. Chiudila e riapri la copia aggiornata.
startup-native-path-handoff-unconfirmed = OccluView non ha confermato la richiesta di file nativi. Potrebbe essere già in coda; controlla la copia in esecuzione prima di chiuderla e riaprire la copia aggiornata.
crash-report-title = Rapporto di arresto di OccluView
crash-report-version-label = versione
crash-report-thread-label = thread
crash-report-location-label = posizione
crash-report-non-string-payload = payload di panico non testuale
crash-report-unknown-location = posizione sconosciuta
crash-report-unnamed-thread = senza nome

load-error-open-failed = Apertura non riuscita
load-error-add-failed = Aggiunta non riuscita
detail-files-label = File:
detail-error-label = Errore:
detail-layer-label = Livello:
detail-path-label = Percorso:
load-format-reader-failed = lettore di formato non riuscito
load-loader-start-failed-heading = Avvio del thread di caricamento non riuscito
load-scene-start-failed-heading = Impossibile avviare la scena
load-loader-stopped = il caricatore di scene si è fermato prima di restituire un risultato
edit-apply-failed-details-heading = Modifica della selezione multi-livello non riuscita
repair-edit-failed-details-heading = Modifica del livello non riuscita

mesh-export-failed-details-heading = Esportazione del livello non riuscita
mesh-export-unsupported-format-none = formato di esportazione non supportato; scegli un file di output che termini in .ply, .stl o .obj
mesh-export-unsupported-format = formato di esportazione non supportato .{ $extension }; usa .ply, .stl o .obj
mesh-export-invalid-action = l’esportazione del livello ha ricevuto un’azione non di esportazione
mesh-export-layer-unavailable = il livello { $index } non è più disponibile
mesh-export-identity-changed = l’identità del livello è cambiata prima dell’esportazione
export-units-unconfirmed = le unità di un livello contrassegnato non sono confermate, quindi la sua dimensione è sconosciuta. Conferma millimetri o metri nel menu di quel livello, poi salva di nuovo
dialog-filter-stl-mesh = Mesh STL
dialog-filter-ply-mesh = Mesh PLY
dialog-filter-obj-mesh = Mesh OBJ
export-scene-error-mixed = un’esportazione di scena non può combinare mesh triangolari e nuvole di punti; esporta quei livelli separatamente
export-scene-error-too-many-vertices = la scena unita ha troppi vertici per una sola mesh
export-scene-error-invalid = la scena unita non ha superato la validazione della mesh
export-scene-failed-details-heading = Esportazione della scena non riuscita
export-layers-failed-summary = { $failed ->
    [one] Esportazione di { $failed } livello non riuscita
   *[other] Esportazione di { $failed } livelli non riuscita
}
export-layers-failed-details-heading = Esportazione in blocco dei livelli non riuscita
export-too-many-collisions = troppe collisioni di nomi simultanee durante l’esportazione

workspace-scene-fallback = Scena
workspace-scene-create-failed = Impossibile creare una scena: { $detail }
workspace-scene-separate-viewport = La nuova scena richiede una vista separata.
workspace-transfer-same-scene = Scegli un’altra scena per il livello.
workspace-transfer-viewport-in-use = Quella vista è già in uso.
workspace-transfer-scene-id-in-use = Quell’identità di scena è già in uso.
workspace-transfer-commit-failed = Impossibile confermare la cronologia di trasferimento ({ $detail }); ripristino: { $rollback }
workspace-transfer-rollback-complete = completato
workspace-transfer-empty = Scegli almeno un livello da spostare.
workspace-transfer-source-closed = La scena di origine non è più aperta.
workspace-transfer-destination-closed = La scena di destinazione non è più aperta.
workspace-transfer-self = Una scena non può ricevere il proprio livello.
workspace-transfer-layer-changed-scenes = Un livello ha cambiato scena prima di applicare la cronologia di trasferimento.
workspace-transfer-already-in-destination = Un livello trasferito esiste già nella destinazione.
workspace-transfer-source-layer-gone = Il livello di origine è scomparso durante il trasferimento.
workspace-transfer-payload-missing-layer = Il trasferimento ha perso un livello selezionato.
workspace-transfer-layer-not-in-destination = Un livello trasferito non è più nella destinazione.
workspace-transfer-already-in-source = Un livello trasferito esiste già nell’origine.
workspace-transfer-destination-layer-gone = Il livello di destinazione è scomparso durante il ripristino.
workspace-transfer-source-empty = La scena di origine non ha livelli da spostare.
workspace-transfer-duplicate-layer = Un livello è stato selezionato più di una volta.
workspace-transfer-layer-missing = Uno dei livelli selezionati non è più nella scena di origine.
workspace-transfer-destination-contains-layer = La destinazione contiene già uno dei livelli selezionati.
workspace-transfer-destination-metadata-missing = I metadati della destinazione creata non sono disponibili.
workspace-transfer-restore-failed = Impossibile ripristinare la scena di destinazione: { $detail }
workspace-transfer-history-changed = La voce della cronologia di trasferimento è cambiata durante la navigazione.
workspace-transfer-rekey-failed = { $detail }; ripristino: { $rollback }

render-failed-details-heading = Rendering non riuscito
gpu-failed-details-heading = errore wgpu non intercettato

update-check-worker-stopped = Il processo di controllo aggiornamenti si è fermato inaspettatamente.
update-download-worker-stopped = Il processo di download dell’aggiornamento si è fermato inaspettatamente.
update-no-download-dir = Nessuna cartella privata disponibile per il download.
update-download-start-failed = Impossibile avviare il download dell’aggiornamento: { $detail }
