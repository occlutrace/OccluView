## OccluView French catalog.
## Keys, attributes and variables must match en.ftl exactly.

app-window-title = OccluView 3D Viewer
align-panel-title = Aligner les scans
meshedit-window-title = Édition de maillages

settings-language-label = Langue
settings-language-auto = Langue du système
settings-language-auto-current = Langue du système — { $language }
settings-language-catalog-fallback = { $tag } n’est pas disponible ; l’anglais est utilisé.
settings-language-save-error = Langue non enregistrée. Nouvel essai…

about-title = À propos d’OccluView
about-tagline = Visionneuse de scans dentaires
about-version = Version { $version }

update-window-title = Mise à jour OccluView
update-available-title = Mise à jour disponible
update-available-body = Version { $version } disponible
update-current-version = Vous avez la { $version }.
update-download = Télécharger la mise à jour
update-open-release = Ouvrir la page de version
update-later = Plus tard
update-skip = Ignorer cette version
update-skip-tooltip = Ne plus proposer cette version ; la suivante sera proposée
update-downloading = Téléchargement d’OccluView { $version }
update-ready-title = OccluView { $version } prêt
update-ready-hint-windows =
    OccluView va se fermer.
    Installateur vérifié. OccluView se fermera pendant l’installation Windows.
update-ready-hint-other =
    L’installateur va s’ouvrir.
    Paquet vérifié. L’installateur système va s’ouvrir — confirmez-y.
update-install-close = Installer et fermer
update-save-first =
    Enregistrez d’abord.
    Enregistrez vos modifications et terminez l’outil actif avant l’installation.
update-failed-title = Échec de la mise à jour
update-dismiss = Rejeter

error-open-title = Impossible d’ouvrir le fichier
error-add-title = Impossible d’ajouter le fichier

## Help surface.

help-title = Commandes clavier et souris
help-close = Fermer
help-gesture-rmb-drag = Glisser BRD
help-gesture-mmb-drag = Glisser BMM
help-gesture-wheel-pinch = Molette / pincement
help-gesture-mmb-click = Clic BMM
help-gesture-mmb-scene-tab = BMM : onglet de scène
help-gesture-open = Ctrl/Command+O
help-gesture-undo = Ctrl/Command+Z
help-gesture-redo = Ctrl/Command+Y / Ctrl/Command+Maj+Z
help-gesture-delete = Suppr

help-basic-tools = Éditer / Aligner / Vue en coupe
help-basic-sculpt = Ajouter/Retirer / Lisser
help-basic-close-scene = Fermer la scène par son onglet ou titre
workspace-middle-close-hint = Clic central pour fermer la scène
help-section-navigation = Navigation
help-section-tools = Outils
help-section-mesh-editing = Édition de maillages
help-section-sculpt = Sculpture
help-section-align-measure = Alignement et mesure
help-section-cut-view = Vue en coupe
help-section-layers-preview = Calques et aperçu de l’Explorateur

help-hintline-navigation = Glisser BRD orbite · BMM panoramique · molette/pincement zoom · clic BMM focus
help-hintline-navigation-macos-pan = Glisser BRD orbite · BMM panoramique · défilement trackpad panoramique · molette/pincement zoom · clic BMM focus
help-hintline-navigation-macos-zoom = Glisser BRD orbite · BMM panoramique · défilement trackpad zoome · molette/pincement zoom · clic BMM focus
help-hintline-mesh-editing = Clic BG sélectionne · Maj+clic désélectionne · rectangle · Ctrl+Z annule
help-hintline-sculpt = BG sculpte · Maj change de mode · Maj+molette taille · Ctrl+molette force
help-hintline-align = BG place · Ctrl/Command+glisser pivote · Maj+glisser efface · BRD annule
help-hintline-cut = BG plante ou déplace · Ctrl+molette en Section redimensionne · F inverse · Échap ferme
help-hintline-measure = BG mesure · BRD efface · molette zoom · Échap ferme

help-hint-navigation-orbit-the-camera = Orbiter la caméra
help-hint-navigation-pan-the-camera = Déplacer la caméra
help-hint-navigation-pan-the-camera-2 = Déplacer la caméra
help-hint-navigation-zoom-toward-the-pointer = Zoomer vers le pointeur
help-hint-navigation-recenter-on-the-surface = Recentrer sur la surface
help-hint-navigation-recenter-on-the-surface-when-enabled = Recentrer si activé
help-hint-navigation-open-the-layer-or-scene-menu-when-stationary = Ouvrir le menu calque/scène d’un clic fixe
help-hint-tools-open-a-file = Ouvrir un fichier
help-hint-tools-open-cut-view = Ouvrir la vue en coupe
help-hint-tools-arm-the-ruler = Armer la règle
help-hint-tools-arm-thickness = Armer l’épaisseur
help-hint-tools-open-align = Ouvrir l’alignement
help-hint-tools-open-mesh-editing = Ouvrir l’édition de maillages
help-hint-mesh-editing-select-a-face = Sélectionner une face
help-hint-mesh-editing-unmark-a-face-or-screen-selection = Désélectionner face ou sélection
help-hint-mesh-editing-select-faces-in-a-screen-rectangle = Sélectionner dans un rectangle
help-hint-mesh-editing-draw-a-freehand-selection-outline = Tracer un contour libre
help-hint-mesh-editing-close-and-apply-a-lasso-outline = Fermer et appliquer le lasso
help-hint-mesh-editing-cancel-the-active-lasso-outline = Annuler le lasso actif
help-hint-mesh-editing-select-all-visible-faces = Sélectionner toutes les faces visibles
help-hint-mesh-editing-delete-selected-faces = Supprimer les faces sélectionnées
help-hint-mesh-editing-undo-the-last-mesh-edit = Annuler la dernière édition
help-hint-mesh-editing-redo-the-last-mesh-edit = Rétablir la dernière édition
help-hint-sculpt-choose-add-remove = Choisir ajouter/enlever
help-hint-sculpt-choose-smooth = Choisir lisser
help-hint-sculpt-sculpt-under-the-brush = Sculpter sous le pinceau
help-hint-sculpt-remove-or-strengthen-the-active-brush-mode = Enlever ou renforcer le mode actif
help-hint-sculpt-gentle-relax = Maintenez Ctrl/⌘+Maj pendant le glissement pour lisser doucement les petits détails de surface.
help-hint-sculpt-change-brush-size = Changer la taille du pinceau
help-hint-sculpt-change-brush-intensity = Changer la force du pinceau
help-hint-align-measure-place-an-alignment-point-or-measurement-point = Placer un point d’alignement ou de mesure
help-hint-align-measure-end-a-ruler-on-a-ruler-line = Après le premier point, terminer la règle sur une ligne de mesure ; cette extrémité glisse le long de la ligne
help-hint-align-measure-switch-between-any-angle-and-90 = Basculer entre angle libre et 90° par rapport à la ligne
help-hint-align-measure-rotate-a-scan-in-align-s-manual-mode = Pivoter un scan en mode manuel
help-hint-align-measure-erase-an-align-exclusion-region = Effacer une zone d’exclusion
help-hint-align-measure-change-align-exclusion-brush-size = Changer la taille du pinceau d’exclusion
help-hint-align-measure-undo-the-last-alignment-point-when-stationary = Annuler le dernier point d’un clic fixe
help-hint-align-measure-clear-measurements-when-stationary = Effacer les mesures d’un clic fixe
help-hint-align-measure-close-the-active-measurement-tool = Fermer l’outil de mesure
help-hint-cut-view-plant-or-move-the-cut-disc = Planter ou déplacer le disque
help-hint-cut-view-change-disc-size = Changer la taille du disque
help-hint-cut-view-zoom-the-section-view = Zoom de la vue en coupe
help-hint-cut-view-flip-the-kept-half-while-planted = Inverser la moitié gardée
help-hint-cut-view-unplant-the-disc-or-close-cut-view = Retirer le disque ou fermer la vue
help-hint-layers-preview-hide-the-layer-under-the-pointer = Masquer le calque sous le pointeur
help-hint-layers-preview-restore-the-last-hidden-layer = Restaurer le dernier calque masqué
help-hint-layers-preview-toggle-layer-translucency = Basculer la translucidité
help-hint-layers-preview-orbit-the-preview-model = Orbiter le modèle
help-hint-layers-preview-zoom-the-preview-model = Zoom du modèle
help-hint-layers-preview-frame-the-preview-model = Cadrer le modèle
help-hint-layers-preview-toggle-preview-wireframe = Basculer le filaire

## Toolbar, empty state.

toolbar-open-label = Ouvrir
toolbar-open-hint = Ouvrir des fichiers 3D ({ $shortcut })
dialog-filter-3d-files = Fichiers 3D
toolbar-recent-hint = Fichiers récents
toolbar-add-label = Ajouter
toolbar-add-hint = Ajouter des fichiers à la scène
toolbar-cut-label = Vue en coupe
toolbar-cut-hint = Couper le modèle par un plan ({ $shortcut })
toolbar-cut-unavailable = La vue en coupe exige un calque visible
cut-blocked-by-edit = Terminez l’édition de maillages avant d’ouvrir la vue en coupe
toolbar-ruler-label = Règle
toolbar-ruler-hint = Mesurer une distance : deux points sur le modèle ({ $shortcut })
toolbar-thickness-label = Épaisseur
toolbar-thickness-hint = Sonder l’épaisseur : un point sur la paroi ({ $shortcut })
toolbar-measure-needs-layer = Mesurer exige un calque visible
toolbar-align-label = Aligner
toolbar-align-hint = Assembler deux scans : un point sur chacun ({ $shortcut })
toolbar-edit-label = Éditer
toolbar-edit-open = Édition de maillages ouverte
toolbar-edit-hint = Édition de maillages : sélection et sculpture ({ $shortcut })
toolbar-settings-label = Réglages
toolbar-settings-hint = Ouvrir les préférences

empty-open-file = Ouvrir un fichier 3D
empty-formats-hint = STL · PLY · OBJ · GLB · OFF — ou déposez des fichiers ici

## Loading and export.

load-queued = { $count ->
    [one] { $count } calque en file
   *[other] { $count } calques en file
}
load-opening = { $count ->
    [one] Ouverture de { $count } fichier…
   *[other] Ouverture de { $count } fichiers…
}
load-adding = { $count ->
    [one] Ajout de { $count } fichier…
   *[other] Ajout de { $count } fichiers…
}
load-open-failed-start = Échec d’ouverture : chargeur non démarré
load-add-failed-start = Échec d’ajout : chargeur non démarré
load-loader-failed-summary = Le chargeur de scène n’a pas pu démarrer.
load-file-too-large = Le fichier fait { $size } GiB, au-delà des { $limit } GiB lus d’un seul tenant
load-memory-budget-exceeded = La scène actuelle et ces fichiers nécessitent environ { $size } GiB ; la limite d’importation est de { $limit } GiB. Fermez des calques ou chargez moins de fichiers.
load-memory-needs-larger-computer = L’ouverture demande environ { $size } GiB de mémoire et la visionneuse peut en utiliser { $limit } GiB sur cet ordinateur. Un ordinateur avec au moins { $memory } Go de mémoire peut l’ouvrir. Ou fermez des calques et chargez moins de fichiers.
load-action-failed-open = Échec d’ouverture : { $detail }
load-action-failed-add = Échec d’ajout : { $detail }
load-superseded-parked-open = Une ouverture plus récente attend : répondez d’abord à son invite

export-nothing-visible = Rien de visible à enregistrer
export-unsupported-format = Format de sortie non pris en charge
export-scene-saved = Scène enregistrée : { $path }
export-scene-saved-unmerged = Scène enregistrée (textures non fusionnées) : { $path }
export-scene-failed-title = Enregistrement impossible
export-scene-failed-summary = Enregistrement impossible : { $detail }
export-layers-saved = { $written ->
    [one] { $written } calque enregistré dans { $dir }
   *[other] { $written } calques enregistrés dans { $dir }
}
export-layers-saved-failed = { $written ->
    [one] { $written } calque enregistré dans { $dir }
   *[other] { $written } calques enregistrés dans { $dir }
}; { $failed ->
    [one] { $failed } non écrit
   *[other] { $failed } non écrits
}
export-layers-saved-renamed = { $written ->
    [one] { $written } calque enregistré dans { $dir }
   *[other] { $written } calques enregistrés dans { $dir }
}; { $renamed ->
    [one] { $renamed } fichier renommé pour garder l’existant
   *[other] { $renamed } fichiers renommés pour garder l’existant
}
export-layers-saved-failed-renamed = { $written ->
    [one] { $written } calque enregistré dans { $dir }
   *[other] { $written } calques enregistrés dans { $dir }
}; { $failed ->
    [one] { $failed } non écrit
   *[other] { $failed } non écrits
}; { $renamed ->
    [one] { $renamed } fichier renommé pour garder l’existant
   *[other] { $renamed } fichiers renommés pour garder l’existant
}
mesh-exported-aligned = { $name } exporté en position alignée comme { $format } : { $path }
mesh-exported-aligned-warnings = { $name } exporté en position alignée comme { $format } (avertissements : { $warnings }) : { $path }
mesh-exported-unmoved = { $name } exporté (scan non déplacé) comme { $format } : { $path }
mesh-exported-unmoved-warnings = { $name } exporté (scan non déplacé) comme { $format } (avertissements : { $warnings }) : { $path }
mesh-warning-vertex-colors = couleurs de sommets non incluses
mesh-warning-uvs = UV non inclus
mesh-warning-texture-image = image de texture non incluse
mesh-warning-vertex-alpha = l’alpha des sommets n’a pas été écrit
mesh-export-warnings = Avertissements d’exportation : { $warnings }
mesh-export-failed-title = Export du calque impossible
mesh-export-failed-summary = Export du calque impossible : { $detail }

## Repair card and toasts.

repair-title = Réparation de maillages
repair-clean-headline = Rien à réparer — maillage propre
repair-line-welded = { $count ->
    [one] { $grouped } sommet dupliqué soudé
   *[other] { $grouped } sommets dupliqués soudés
}
repair-line-slivers = { $count ->
    [one] { $grouped } face dégénérée supprimée
   *[other] { $grouped } faces dégénérées supprimées
}
repair-line-duplicate-faces = { $count ->
    [one] { $grouped } face dupliquée supprimée
   *[other] { $grouped } faces dupliquées supprimées
}
repair-line-nonmanifold = { $count ->
    [one] { $grouped } arête non-manifold réparée
   *[other] { $grouped } arêtes non-manifold réparées
}
repair-line-bowtie = { $count ->
    [one] { $grouped } sommet bowtie divisé
   *[other] { $grouped } sommets bowtie divisés
}
repair-line-reoriented = { $count ->
    [one] { $grouped } triangle réorienté
   *[other] { $grouped } triangles réorientés
}
repair-line-flipped = { $count ->
    [one] { $grouped } partie retournée
   *[other] { $grouped } parties retournées
}
repair-line-debris = { $count ->
    [one] { $grouped } débris supprimé
   *[other] { $grouped } débris supprimés
}
repair-line-pinholes = { $count ->
    [one] { $grouped } micro-trou rebouché
   *[other] { $grouped } micro-trous rebouchés
}
repair-line-unused = { $count ->
    [one] { $grouped } sommet inutile supprimé
   *[other] { $grouped } sommets inutiles supprimés
}
repair-open-rims = { $count ->
    [one] { $grouped } bord ouvert (limite du scan)
   *[other] { $grouped } bords ouverts (limite du scan)
}
repair-skipped-rims = { $count ->
    [one] { $grouped } bord non rebouché (non simple)
   *[other] { $grouped } bords non rebouchés (non simples)
}
repair-copy-title = Rapport de réparation — { $layer }
repair-copy-before = Avant : { $vertices } sommets, { $triangles } triangles
repair-copy-after = Après : { $vertices } sommets, { $triangles } triangles
repair-copy-welded = Sommets dupliqués soudés
repair-copy-slivers = Faces dégénérées supprimées
repair-copy-duplicate-faces = Faces dupliquées supprimées
repair-copy-nonmanifold = Arêtes non-manifold réparées
repair-copy-bowtie = Sommets bowtie divisés
repair-copy-reoriented = Triangles réorientés
repair-copy-flipped = Parties retournées
repair-copy-debris = Débris supprimés
repair-copy-debris-faces = Faces de débris supprimées
repair-copy-pinholes = Micro-trous rebouchés
repair-copy-unused = Sommets inutiles supprimés
repair-copy-open-rims = Bords ouverts restants (limite du scan)
repair-copy-skipped-rims = Bords ignorés (non simples)
repair-toast-welded = { $count ->
    [one] soudé { $count } sommet
   *[other] soudés { $count } sommets
}
repair-toast-slivers = { $count ->
    [one] supprimée { $count } face dégénérée
   *[other] supprimées { $count } faces dégénérées
}
repair-toast-duplicate-faces = { $count ->
    [one] { $count } face dupliquée
   *[other] { $count } faces dupliquées
}
repair-toast-nonmanifold = { $count ->
    [one] réparée { $count } arête non-manifold
   *[other] réparées { $count } arêtes non-manifold
}
repair-toast-bowtie = { $count ->
    [one] divisé { $count } bowtie
   *[other] divisés { $count } bowties
}
repair-toast-reoriented = { $count ->
    [one] réorienté { $count } triangle
   *[other] réorientés { $count } triangles
}
repair-toast-flipped = { $count ->
    [one] retournée { $count } partie inversée
   *[other] retournées { $count } parties inversées
}
repair-toast-debris = { $count ->
    [one] supprimé { $count } débris
   *[other] supprimés { $count } débris
}
repair-toast-pinholes = { $count ->
    [one] rebouché { $count } micro-trou
   *[other] rebouchés { $count } micro-trous
}
repair-toast-unused = { $count ->
    [one] supprimé { $count } sommet inutile
   *[other] supprimés { $count } sommets inutiles
}
repair-toast-skipped = { $count ->
    [one] { $count } bord ignoré (non simple)
   *[other] { $count } bords ignorés (non simples)
}
repair-toast-done = Réparé { $layer } : { $parts }
repair-toast-clean-rims = Maillage déjà propre : { $layer }, { $count ->
    [one] { $count } bord ouvert
   *[other] { $count } bords ouverts
}
repair-toast-clean = Maillage déjà propre : { $layer }
repair-edit-busy = Édition de calque en cours
repair-units-unconfirmed = Les unités de { $layer } ne sont pas confirmées, sa taille est donc inconnue. Confirmez les millimètres ou les mètres dans le menu de ce calque, puis réparez à nouveau
repair-edit-failed-title = Édition du calque impossible
repair-edit-failed-summary = Édition du calque impossible : { $detail }
edit-locked-status = { $status } (non annulable : instantané trop volumineux)

## Layers overlay, layer menu, scene menu.

layers-title = Calques
layers-count = { $count ->
    [one] { $count } calque
   *[other] { $count } calques
}
layers-row-hide = Masquer le calque
layers-row-show = Afficher le calque
layers-row-opacity = Opacité du calque
layers-row-remove = Supprimer le calque

layer-menu-next-tint = Teinte suivante
layer-menu-hide-colors = Masquer les couleurs du scan
layer-menu-show-colors = Afficher les couleurs du scan
layer-menu-disable-texture = Désactiver la texture
layer-menu-show-texture = Afficher la texture
layer-menu-mesh-editing = Édition de maillages
layer-menu-split-bridge = Séparer le bridge…
layer-menu-repair = Réparation de maillages
layer-menu-flip-normals = Inverser les normales
layer-menu-export = Exporter le calque…
layer-menu-hide-wireframe = Masquer le filaire
layer-menu-show-wireframe = Filaire superposé
layer-menu-remove = Supprimer le calque

scene-menu-title = Scène
scene-menu-save = Enregistrer la scène sous…
scene-menu-save-each = Enregistrer chaque calque…
scene-menu-reset = Réinitialiser les positions
scene-menu-fit = Cadrer la vue

## Mesh editor palette.

meshedit-tab-edit = Édition de maillages
meshedit-tab-sculpt = Sculpture
meshedit-cancel-session = Annuler la session (modifs annulées)
meshedit-section-selection = Sélection
meshedit-section-edit-selection = Modifier la sélection
meshedit-section-close-holes = Reboucher les trous
meshedit-section-sculpt = Sculpture
meshedit-cell-lasso = Lasso
meshedit-cell-lasso-hint = Contour libre : clic place des points, double-clic ferme · Maj désélectionne
meshedit-cell-object = Objet
meshedit-cell-object-hint = Clic sur un objet entier d’un STL composé de plusieurs parties · Maj désélectionne
meshedit-cell-surface = Surface
meshedit-cell-surface-hint = Ne marquer que la surface avant visible
meshedit-cell-through = À travers
meshedit-cell-through-hint = Marquer à travers le maillage, dos cachés inclus
meshedit-cell-all = Tout
meshedit-cell-all-hint = Tout marquer (Ctrl+A)
meshedit-cell-none = Rien
meshedit-cell-none-hint = Effacer le marquage
meshedit-cell-invert = Inverser
meshedit-cell-invert-hint = Échanger marqués et non marqués
meshedit-cell-delete = Supprimer
meshedit-cell-delete-hint = Supprimer les faces marquées
meshedit-cell-crop = Rogner
meshedit-cell-crop-hint = Ne garder que la zone marquée, supprimer le reste
meshedit-cell-cut = Couper
meshedit-cell-cut-hint = Déplacer les faces vers un nouveau maillage — l’original reste
meshedit-cell-separate = Séparer
meshedit-cell-separate-hint = Diviser la région en un maillage par partie connexe
meshedit-cell-close-holes = Reboucher
meshedit-cell-close-holes-hint = Reboucher seulement si les faces voisines sont marquées. Les bords du scan restent ouverts.
meshedit-sculpt-addremove = Ajouter / Enlever
meshedit-sculpt-addremove-hint = Apporter de la matière en glissant ; Maj creuse. Ctrl/⌘+Maj lisse doucement les petits détails de surface. Maj+molette redimensionne, Ctrl+molette change la force. Touche : 1.
meshedit-sculpt-smooth = Lisser
meshedit-sculpt-smooth-hint = Détendre la surface en glissant ; Maj renforce le lissage. Maj+molette redimensionne, Ctrl+molette change la force. Touche : 2.
meshedit-section-sculpt-tip = Pointe
meshedit-sculpt-tip-ball = Sphère
meshedit-sculpt-tip-ball-hint = Empreinte ronde : maximale au centre, s’estompant vers le bord.
meshedit-sculpt-tip-knife = Lame
meshedit-sculpt-tip-knife-hint = Lame étroite qui s’élargit perpendiculairement au tracé.
meshedit-sculpt-tip-cylinder = Cylindre
meshedit-sculpt-tip-cylinder-hint = Empreinte plate à bord adouci, pour niveler une face.

meshedit-slider-size = Taille
meshedit-slider-size-hint = Taille du pinceau (Maj + molette)
meshedit-slider-force = Force
meshedit-slider-force-hint = Force du pinceau (Ctrl + molette)
meshedit-limit-value = Périmètre maximal
meshedit-limit-label = limite
meshedit-limit-checkbox-hint = Limiter la réparation aux bords jusqu’à ce périmètre
meshedit-limit-drag-hint = Désactivé rebouche tout trou sûr de la zone ; le bord reste ouvert
meshedit-status-unsaved = Modifs non enregistrées
meshedit-status-unsaved-hint = Non validé : OK applique, Annuler abandonne les modifications
meshedit-status-hint-sculpt = Glisser pour sculpter · BRD orbite
meshedit-status-hint-object = Clic sur un objet pour le prendre entier · Maj désélectionne
meshedit-status-hint-lasso = Clic trace · double-clic ferme · Maj désélectionne
meshedit-status-hint-default = Glisser un cadre · Maj désélectionne · Suppr efface
meshedit-session-undo = Annuler
meshedit-session-undo-hint = Annuler la dernière édition (Ctrl+Z)
meshedit-session-redo = Rétablir
meshedit-session-redo-hint = Rétablir l’édition annulée (Ctrl+Y)
meshedit-session-cancel = Annuler
meshedit-session-cancel-hint = Jeter toutes les éditions de la session
meshedit-session-done = OK
meshedit-session-done-hint = Appliquer et fermer l’éditeur

## Align Scans window.

align-tab-auto = Auto
align-tab-manual = Manuel
align-constraint-free = Libre
align-constraint-free-hint = Glisser le scan dans tous les sens
align-constraint-z = Vertical
align-constraint-z-hint = Glisser seulement en vertical
align-constraint-xy = Plan
align-constraint-xy-hint = Glisser seulement à l’horizontale
align-manual-drag-hint = Faites glisser un scan pour le déplacer · Ctrl+glisser le fait tourner autour de son centre en suivant le curseur ; au bord, il roule
align-undo = Annuler
align-undo-hint = Un pas en arrière
align-redo = Rétablir
align-redo-hint = Un pas en avant
align-prompt-moving = Cliquez le scan mobile
align-prompt-other = Même point, autre scan
align-prompt-alternate = Cliquez des points correspondants
align-prompt-hint = Clic en alternant aux mêmes endroits des deux maillages
align-prompt-drag = Faites glisser un scan
align-prompt-more = Encore une paire
align-orient-any = Libre
align-orient-facing = Opposé
align-orient-same = Même
align-prompt-placed = { $count ->
    [one] { $count } flèche placée
   *[other] { $count } flèches placées
}
align-back = Retour
align-back-hint = Annuler une flèche — clic droit pareil
align-clear = Effacer
align-clear-hint = Jeter les flèches et rechoisir deux scans — ils restent en place
align-fit-perform = Aligner
align-fit-perform-hint = Amener le maillage sur les flèches — deux flèches minimum
align-fit-refine = Ajustement fin
align-fit-refine-hint = Affinez la pose approximative actuelle sur les surfaces proches qui correspondent. Placez d’abord les points approximativement, ou sautez cette étape si les scans sont déjà proches. Vérifiez le résultat avant de l’accepter
align-max-influence = Influence max.
align-max-influence-hint = Seule la surface située à moins de cette distance du scan fixe est mesurée sur la carte d’écart. Une grande valeur peut nuire au résultat
align-orientation-match = L’orientation doit correspondre
align-orientation-inverted = L’orientation doit correspondre inversée
align-orientation-ignored = Orientation ignorée
align-orientation-either-hint = Accepte les deux sens. Calcul souvent bien plus long
align-exclude = Exclure
align-exclude-hint = Peindre la surface à ignorer
align-commit-cancel = Annuler
align-commit-cancel-hint-moved = Tout remettre et fermer — Ctrl+Z ramène l’alignement
align-commit-cancel-hint-clean = Fermer sans rien changer
align-commit-done = OK
align-commit-done-hint = Garder l’alignement et fermer — exporter pour écrire

## Deviation map.

align-map-heatmap = Carte de chaleur
align-map-heatmap-hint = Colorer un scan par sa distance à l’autre
align-map-requires-refine = Lancez d’abord Ajustement fin
align-map-max = max
align-map-min = min
align-map-not-measured = non mesuré
align-map-not-measured-hint = Aucune surface de l’autre scan à portée de ces sommets. Dent ou bridge sur un seul scan : normal, pas une erreur — rien à mesurer.

## Align roles, brush, mask commands, align status lines.

align-pair-decided = { $moving } → { $fixed }
align-pair-guessed = { $moving } → { $fixed } (supposé)
align-pair-hint-decided = { $moving } bouge, { $fixed } reste
align-pair-hint-guessed = Aucun clic, supposé par ordre d’ouverture. Premier clic décide : { $moving } bouge, { $fixed } reste
align-pair-swap = Inverser
align-pair-swap-hint = Ajuster dans l’autre sens — les flèches suivent

align-brush-title = Pinceau
align-brush-close = Fermer le pinceau — les marques sont conservées
align-brush-mesh-selection = Sélection du maillage
align-brush-moving = Mobile
align-brush-fixed = Fixe
align-brush-both = Les deux
align-brush-both-hint = Peindre et appliquer sur les deux scans — la surface sous le curseur reçoit le trait
align-brush-size = Taille
align-brush-inverse = Effacer
align-brush-inverse-hint = Un glisser simple efface au lieu de marquer. Maj inverse à nouveau
align-brush-auto-radius = Rayon auto
align-brush-auto-radius-hint = Rayon gardé à chaque bout de flèche
align-brush-size-status = Pinceau { $size } mm
align-status-no-summary = Aucune surface comparable

align-mask-fit-everywhere = Partout
align-mask-fit-everywhere-hint = Effacer tout marquage
align-mask-fit-everywhere-report =
    Marques effacées
    ajustement sur tout le scan
align-mask-fit-everywhere-report-one = { $name } : marques effacées
align-mask-fit-nowhere = Nulle part
align-mask-fit-nowhere-hint = Marquer tout le maillage — ajustement sans effet
align-mask-fit-nowhere-report =
    Maillage entier marqué
    ajustement sans effet
align-mask-fit-nowhere-report-one = { $name } : scan entier exclu de l’ajustement
align-mask-invert = Inverser
align-mask-invert-hint = Marquer le non marqué et inversement
align-mask-invert-report = Marques inversées
align-mask-invert-report-one = { $name } : marques inversées
align-mask-automatic = Auto
align-mask-automatic-hint = Ajuster sur une petite zone à chaque bout
align-mask-automatic-report = Ajustement aux bouts de flèche
align-mask-automatic-report-one = { $name } : ajustement uniquement autour des pointes de flèche
align-mask-automatic-empty =
    Correspondance partout 
    la région couvrait tout le scan, rien n’a donc été exclu

align-status-half-dropped = Flèche à moitié posée jetée
align-status-turned = Paire retournée
align-status-cleared = Paire effacée
align-status-two-scans = Deux scans en vue — un point sur chacun
align-status-no-surface =
    Pas de surface ici
    Un nuage de points n’a pas de surface à apparier
align-status-moved = Point déplacé
align-status-wrong-scan =
    Troisième scan
    Ce scan n’est pas de la paire — Effacer et recommencer
align-status-one-scan = L’un des scans
align-status-place-first =
    Cliquez d’abord les deux
    D’abord un point sur chaque scan
align-status-scaled =
    Scan mis à l’échelle
    Ce scan porte un placement à l’échelle, non alignable
align-status-pose-refused =
    Scan indisponible
    Ajustement terminé, mais son scan n’est plus là
align-status-worker-unavailable =
    Alignement arrêté
    Le processus d’alignement s’est arrêté — relancez l’outil
align-fit-busy = Un ajustement est déjà en cours — la fenêtre se débloque à la fin
align-status-measure-dropped =
    Mesure jetée
    le pinceau possède les couleurs
align-status-measure-unavailable =
    Mesure non appliquée
    le scan a changé ; relancez Ajustement fin
align-status-map-elsewhere =
    Carte de chaleur retirée
    Carte de chaleur retirée : la pose peut changer ici — relancez Ajustement fin pour la retrouver

## Align result status lines.

align-status-measured = Carte de chaleur mise à jour
align-status-aligned-points = Aligné par points
align-status-aligned =
    Aligné par points
    lancez Ajustement fin pour caler les surfaces.
align-status-refined = Ajustement fin prêt
align-status-remeasure =
    { $reason }
    relancer Ajustement fin pour mesurer
align-status-settings-changed = Réglages de correspondance modifiés
align-status-visibility-changed = Visibilité d’un scan sélectionné modifiée
align-drag-moving = Déplacement de { $name } à la main
align-drag-unrecorded =
    Hors de l’historique
    Déplacé à la main, mais cette étape n’a pas rejoint l’historique — Ctrl+Z ne l’annulera pas
align-drag-moved =
    { $name } : déplacement de { $moved } mm à la main
    (Ctrl+Z annule)
align-status-moved-hand = Déplacé à la main
align-status-scan-changed = Le scan a changé
align-status-hidden =
    Calque masqué 
    { $name }. Affichez-le pour aligner dessus
align-status-markings-changed = Marques changées
align-status-place-arrow-first =
    Placez une flèche
    Placer au moins une flèche avant de marquer

## Unsaved-work guards and error dialog buttons.

guard-replace-title = Édition en cours
guard-replace-headline-session = Non enregistré : { $layer }
guard-replace-headline-one = 1 calque non enregistré
guard-replace-headline-many = { $count } calques non enregistrés
guard-replace-detail =
    Les modifications seront perdues.
    Ouvrir une scène ferme la session et jette le non enregistré.
guard-replace-destructive = Jeter et ouvrir
guard-remove-headline = Non enregistré : { $layer }
guard-remove-detail =
    Ses modifications seront perdues.
    Supprimer le calque jette le non enregistré.
guard-remove-destructive = Jeter et supprimer
guard-save = Enregistrer…
guard-cancel = Annuler

error-retry-graphics = Réessayer
error-close = Fermer
error-details = Détails de l’erreur
error-copy-details = Copier les détails

about-website = Site web
about-source = Sources
about-licenses = Licences tierces
about-license-kind = Licence Apache 2.0
about-graphics = Graphiques : { $adapter }

## Mesh-edit operations, undo/redo, sculpt, measure, cut ruler, scene menu.

edit-select-faces-first = Sélectionner d’abord des faces du maillage
edit-no-changes = Aucun changement : { $layer }
edit-apply-failed-title = Édition de la sélection impossible
edit-apply-failed-summary = Édition de la sélection impossible : { $detail }
edit-selected-faces = { $faces ->
    [one] { $faces } face sélectionnée
   *[other] { $faces } faces sélectionnées
}
edit-selected-faces-across = { $faces ->
    [one] { $faces } face sélectionnée sur { $layers } calques
   *[other] { $faces } faces sélectionnées sur { $layers } calques
}

holes-nothing = Rien à reboucher : { $layer }
holes-partial = { $segments }, aucun trou rebouché : { $layer }
holes-closed = { $filled ->
    [one] Rebouché { $filled } trou
   *[other] Rebouchés { $filled } trous
}
holes-closed-detail = { $closed } : { $layer }
holes-closed-segments = { $closed } ({ $segments }) : { $layer }
holes-seg-healed = { $n ->
    [one] { $n } accroc réparé
   *[other] { $n } accrocs réparés
}
holes-seg-border = bord du scan laissé ouvert
holes-seg-oversize-limit = { $n ->
    [one] { $n } trou au-delà de la limite de { $limit } mm
   *[other] { $n } trous au-delà de la limite de { $limit } mm
}
holes-seg-oversize = { $n ->
    [one] { $n } trou trop grand
   *[other] { $n } trous trop grands
}
holes-seg-damaged = { $n ->
    [one] { $n } bord abîmé ignoré
   *[other] { $n } bords abîmés ignorés
}
holes-seg-partial = { $n ->
    [one] { $n } trou en partie seulement dans la sélection
   *[other] { $n } trous en partie seulement dans la sélection
}
batchedit-delete = Sélection supprimée
batchedit-crop = Rogné à la sélection
batchedit-cut = Sélection coupée vers un nouveau calque
batchedit-separate = Sélection séparée
batchedit-invert = Normales inversées
batch-close-holes = Trous intérieurs rebouchés
batch-delete = Sélection supprimée
batch-crop = Rogné à la sélection
batch-cut = Sélection coupée
batch-separate = Sélection séparée
batch-edited = Sélection éditée
batchedit-edited = Calque édité
edit-applied-status = { $action } : { $layer }
batchedit-status = { $label } sur { $n ->
    [one] { $n } calque visible
   *[other] { $n } calques visibles
}

select-covers-all = La sélection couvre déjà tout : { $layer }
select-covers-remove = Tout est couvert — supprimez plutôt le calque : { $layer }
select-splits = La sélection se divise en { $parts } — affinez : { $layer }
select-texture-budget = Séparer en { $parts } parties copierait la texture au-delà de la limite de mémoire — affinez : { $layer }
select-faces-cannot = Faces non sélectionnables : { $layer }

undo-nothing = Rien à annuler
redo-nothing = Rien à rétablir
undo-undid = Édition annulée : { $layer }
undo-unavailable = Annulation impossible — la scène a changé : { $layer }
redo-redid = Édition rétablie : { $layer }
redo-unavailable = Rétablissement impossible — la scène a changé : { $layer }

sculpt-armed-addremove = Ajouter/Enlever : glisser pour apporter, Maj creuse ; Ctrl/⌘+Maj lisse doucement les petits détails
sculpt-armed-smooth = Lisser : glisser pour détendre, Maj renforce
sculpt-off = Sculpture désactivée
sculpt-applied-undo = Sculpture appliquée (Ctrl+Z annule)
sculpt-applied-locked = Sculpture appliquée (non annulable : instantané trop volumineux)
sculpt-failed-title = Sculpture échouée
sculpt-failed = Impossible de sculpter ce calque : { $detail }
sculpt-worker-stopped = Processus de sculpture arrêté : { $detail }
sculpt-preparing = Préparation de la sculpture…
sculpt-nonuniform-scale = La sculpture exige un maillage à l’échelle uniforme
sculpt-failure-worker-panicked = Le processus de sculpture a planté : { $detail }
sculpt-failure-spawn = Impossible de démarrer le processus de sculpture : { $detail }
sculpt-failure-kernel-pool = Impossible de créer le pool de noyaux de sculpture : { $detail }
sculpt-failure-missing-undo-baseline = Le trait de sculpture n’a pas de référence d’annulation
sculpt-failure-shadow-poisoned = Le verrou d’ombre de sculpture est empoisonné
sculpt-failure-shadow-shape = L’ombre de sculpture ne correspond plus au maillage actif
sculpt-failure-invalid-vertex-index = Le processus de sculpture a renvoyé un index de sommet invalide
sculpt-failure-worker-state-poisoned = L’état du processus de sculpture est corrompu — relancez Sculpture
sculpt-failure-vertex-count-changed = Le résultat de sculpture a modifié le nombre de sommets
sculpt-failure-topology-rebuild = Échec de reconstruction de la topologie de sculpture : { $detail }
sculpt-worker-unavailable = Sculpture indisponible
sculpt-input-overflow = Trait de sculpture annulé : trop de changements rapides du pinceau. Recommencez le trait.
sculpt-finishing = Finition du trait…
sculpt-finishing-history = Finition avant l’historique…
sculpt-lasso-armed = Lasso armé : clic ou glisser trace ; Entrée, double-clic ou clic sur le point de départ ferme
sculpt-lasso-off = Lasso désarmé
sculpt-object-on = Choisir objet : clic pour le prendre entier
sculpt-object-off = Choisir objet désactivé
sculpt-selection-cleared = Sélection effacée
sculpt-through-on = Sélection à travers
sculpt-through-off = Sélection de surface

## Session close-outs and layer shortcuts.

session-applied = Session appliquée
session-reverted = Session annulée
edit-session-busy = Terminer ou annuler la session d’abord
layers-none-hidden = Aucun calque masqué à ramener
layer-opaque-again = Opaque à nouveau : { $label }
layer-translucent = Translucide : { $label } (Maj+clic BMM restaure)
layer-restored = Affiché à nouveau : { $label }
layer-hidden = Masqué : { $label } (Maj+Ctrl+clic BMM restaure)
layer-unnamed = calque { $n }
layer-removed = Calque supprimé : { $label }
layer-face-selection = Sélection de faces : { $label }

measure-distance = Distance : { $len }
measure-perpendicular = Perpendiculaire : { $len }
measure-to-line = Jusqu’à la ligne : { $len }, angle { $angle }
measure-line-angle = Extrémité sur une ligne
measure-line-angle-free = Angle libre
measure-line-angle-right = 90°
measure-line-angle-hint = Comment une règle rejoint la ligne de mesure d’une autre. Avec un angle libre, l’extrémité se place là où vous cliquez sur la ligne et l’angle est affiché ; à 90°, c’est le pied de la perpendiculaire.
measure-line-angle-shift = bascule tant que la touche est maintenue
measure-thickness = Épaisseur de paroi : { $len }
measure-open-wall = Surface ouverte : pas de paroi opposée dans la normale
measure-open-no-opposite-wall = ouvert : pas de paroi opposée
measure-cannot-probe = Mesure impossible ici : géométrie dégénérée
measure-cleared = Mesures effacées

cut-lines = Lignes
section-panel-title = Section
cut-mesh = Maillage
cut-dist = Dist
cut-dist-hint = Distance : clic sur deux points
cut-thick = Épais
cut-thick-hint = Épaisseur : clic sur un point du contour
cut-close-section = Fermer la section
cut-snap = Aimant
cut-snap-hint = Aimant : les clics s’accrochent au contour
cut-empty = Pas d’intersection
cut-footer-distance = Glisser = déplacer · clic 2 pts = distance · clic droit efface · molette = zoom
cut-footer-thickness = Glisser = déplacer · clic contour = épaisseur · clic droit efface · molette = zoom

## Bridge split panel and align session close-outs.

bridge-panel-title = Séparer le bridge
bridge-mode-place = Poser le disque
bridge-mode-calculating = Calcul…
bridge-mode-ready = Prêt
bridge-mode-failed = Tentative ratée
bridge-kerf = Trait de scie
bridge-disc-size = Taille du disque
bridge-cancel = Annuler
bridge-apply = Séparer le bridge
bridge-err-miss = Le disque rate le bridge. Placez-le dans le connecteur.
bridge-err-tangent = Le disque ne fait que toucher. Traversez le connecteur.
bridge-err-small = Diamètre { $have } mm ; { $need } mm minimum ici.
bridge-err-limit = Cette coupe veut un disque de { $need } mm, au-delà de la limite de { $max } mm.
bridge-err-no-result = Tentative à surface préservée, sans résultat utile. Maillage d’origine gardé.
bridge-err-invalid-cut = Tentative ratée, coupe non validable. Maillage d’origine gardé.
bridge-err-invalid-side = Tentative ratée, { $side } non validable. Maillage d’origine gardé.
bridge-err-gap = Tentative ratée, jeu non conservé. Maillage d’origine gardé.
bridge-err-empty = Le calque n’a pas de maillage à séparer.
bridge-err-invalid = Réglages du disque invalides. Réinitialiser et réessayer.
bridge-err-unusable = Sans résultat utile. Maillage d’origine gardé.

align-session-canceled = Alignement annulé — tout est revenu (Ctrl+Z le ramène)
align-session-closed = Alignement fermé
align-session-closed-running = Alignement fermé — un ajustement tournait, lâché tel quel
align-session-kept = Alignement gardé — exporter le scan pour l’écrire

recent-clear = Effacer les récents
jump-list-recent-scans = Scans récents

scene-already-origin = Tout déjà à sa place d’origine
scene-positions-reset = Positions réinitialisées (Ctrl+Z annule)

## Settings panel, bridge split, render error, tint.

settings-header = Réglages
settings-section-files = Fichiers et export
settings-remember-export = Mémoriser le dossier d’export
settings-remember-export-hint = Même dossier après redémarrage
settings-section-scene = Vue et navigation
settings-frame-on-open = Cadrer à l’ouverture
settings-frame-on-open-hint = Revenir à la vue d’accueil quand un fichier remplace la scène
settings-double-click = Double-clic recentre
settings-double-click-hint = Double-clic recentre la caméra sur le point
settings-orbit = Vitesse orbitale
settings-orbit-hint = Vitesse d’orbite au bouton droit
settings-zoom = Vitesse de zoom
settings-zoom-hint = Ce que chaque cran rapproche
settings-scroll = Défilement
settings-scroll-pan = Déplacer
settings-scroll-zoom = Zoom
settings-background = Fond
settings-bg-gray = Gris
settings-bg-white = Blanc
settings-bg-dark = Sombre
settings-ghost = Fantôme du côté coupé
settings-ghost-hint = En coupe, montrer le côté retiré en fantôme
settings-measurements = Mesures
settings-section-appearance = Apparence
settings-theme = Thème
settings-theme-light = Clair
settings-theme-dark = Sombre
settings-scale = Échelle de l’interface
settings-scale-hint = Met tout à l’échelle ; 1,0 garde le système
settings-section-mesh = Édition de maillages
settings-remember-brush = Mémoriser le pinceau
settings-remember-brush-hint = Garder taille et force entre sessions
settings-section-updates = Mises à jour
settings-check-auto = Vérifier au démarrage
settings-check-now = Vérifier
settings-check-disabled-hint = Vérifications désactivées par l’environnement
settings-check-busy-hint = Une vérification est déjà en cours
settings-update-disabled = Désactivé par l’environnement
settings-update-checking = Vérification…
settings-update-current = À jour
settings-update-skipped = Version ignorée
settings-update-failed = Vérification impossible
settings-save-error = Préférences non enregistrées. Nouvel essai…
settings-save-error-hint = Fichier de préférences indisponible
settings-shortcuts = Raccourcis clavier
settings-shortcuts-hint = Référence clavier et souris (F1)
settings-about = À propos d’OccluView

bridge-busy = Terminer ou annuler la division d’abord
bridge-active = Division déjà active
bridge-target-gone = Cible perdue
bridge-needs-mesh = La division exige un maillage visible
bridge-place-disc = Division : poser le disque séparateur
bridge-canceled-scene = Division annulée : scène fermée
bridge-canceled-camera = Division annulée : pas de caméra
bridge-canceled-changed = Division annulée : maillage changé
bridge-canceled = Division annulée
bridge-calculating = Division : calcul…
bridge-unavailable = Division indisponible pour l’instant
bridge-preview-stale = Aperçu périmé
bridge-not-applied = Division non appliquée
bridge-complete = Division terminée
bridge-complete-surface = Division terminée (surface ; bords naturels intacts)
bridge-complete-locked = Division terminée (non annulable : instantané trop volumineux)

render-failed-title = Rendu impossible
render-failed-summary = Le fichier s’est ouvert, mais le rendu de la vue a échoué.
render-failed-status = Rendu raté

tint-choose = Choisir la teinte
tint-group-model = Modèle
tint-group-overlays = Superpositions contrastées
tint-color-stone-iv = Pierre IV
tint-color-baked = Cuit
tint-color-plaster = Plâtre
tint-color-sage = Sauge
tint-color-wax = Cire
tint-color-glacier = Glacier
tint-color-coral = Corail
tint-color-mint = Menthe
tint-color-lilac = Lilas
tint-color-amber = Ambre
tint-color-cobalt = Cobalt
tint-color-tangerine = Mandarine
tint-color-violet = Violet
tint-color-lime = Citron vert
tint-color-teal = Sarcelle
tint-color-magenta = Magenta
tint-color-crimson = Cramoisi
tint-color-slate = Ardoise

## Status tail: brush, lasso, loading, GPU, align jobs.

brush-no-mesh = Clic sur un point de chaque maillage, puis peindre
lasso-dropped = Lasso lâché
lasso-needs-points = Le lasso veut 3 points minimum
loading-scene = Chargement de la scène…
gpu-failed-status = Le pilote signale un problème
gpu-retry-status = Nouvel essai graphique — si le problème persiste, enregistrez votre travail et redémarrez OccluView
gpu-failed-title = Problème graphique
gpu-failed-summary = Le pilote a signalé un problème pendant le dessin. La vue est peut-être incomplète. Enregistrez et relancez si ça revient.
align-job-align = Alignement…
align-job-refine = Affinage…
align-job-measure = Mesure…
align-markings-dropped =
    Marques jetées
    la surface a changé depuis

## Worker-built align failures.

align-fail-no-surface-fixed =
    Fixe : pas de surface
    Le scan fixe n’a pas de surface utile
align-fail-no-surface-moving =
    Mobile : pas de surface
    Le scan mobile n’a pas de surface utile
align-fail-recolor =
    Carte abandonnée
    Mesure jetée avant coloriage
align-fail-unobservable =
    Carte peu fiable
    La surface ne permet pas une carte de chaleur fiable
align-fail-unvalidated =
    Scans trop volumineux
    Le meilleur ajustement n’a pas été lancé — les scans sont trop volumineux ou la vérification a pris trop de temps
align-fail-incomplete =
    Ajustement incomplet
    L’ajustement fin n’a pas abouti. Relancez-le.
align-reject-toofew =
    Plus de flèches requises
    Ajoutez des flèches ou rapprochez les scans
align-reject-toomany =
    Trop de flèches
    Utilisez au maximum 128 paires de flèches
align-reject-unpaired =
    Terminez chaque flèche
    Complétez les deux côtés de chaque flèche
align-reject-degenerate-plain =
    Écartez davantage les points
    Répartissez les points sur la surface
align-reject-unit =
    Unités différentes
    Les scans utilisent des unités différentes
align-reject-apart =
    Scans trop éloignés
    Vérifiez les flèches et rapprochez les scans
align-reject-inconsistent =
    Flèches incohérentes
    Les flèches ne concordent pas — vérifiez que chacune relie le même point sur les deux scans
align-reject-nonfinite =
    Point non valide
    Le point ou la surface sélectionné n’est pas valide
align-status-stepped = Parcours de l’historique
align-status-moving-hand = Déplacé à la main

## Occlusal contacts: right-click a scan to read where it meets its antagonist.
layer-menu-contacts = Afficher les contacts
layer-menu-hide-contacts = Masquer les contacts

contact-title = Contacts occlusaux
contact-close-hint = Fermer la lecture et retirer les marques des deux scans
contact-against = { $subject } contre { $antagonist }
contact-unknown-layer = un scan qui n’est plus ouvert

contact-mode-marks = Contacts
contact-mode-marks-hint = Là où les surfaces se rencontrent, coloré par profondeur de contact — le reste demeure nu, comme le laisse le papier d’articulation
contact-mode-approach = Approche
contact-mode-approach-hint = À quelle distance se trouve l’autre scan partout, y compris la profondeur de contact

contact-load-label = rouge à
unit-um-suffix = µm
unit-mm-suffix = mm
unit-mm2-suffix = mm²
unit-inches-suffix = in
measure-not-available = n/d
sculpt-prepare-worker-stopped = Le processus de préparation de sculpture s’est arrêté de façon inattendue.
contact-load-hint = La profondeur à laquelle cette échelle atteint le rouge. La déplacer recolore la carte déjà mesurée, sans remesurer.
contact-flatten = Une couleur par contact
contact-flatten-hint = Réduire chaque zone de contact à son point le plus profond. Désactivé conserve la répartition des profondeurs dans chaque marque.
# Label above the list of layers a contact reading can be measured against.
contact-antagonist-pick = Mesuré contre
contact-antagonist-pick-hint = Le scan le plus proche est choisi automatiquement. Choisissez un autre calque pour mesurer contre lui.

contact-legend-deepest = { $mm } mm dans l’occlusion

contact-stats-area = Surface de contact
contact-stats-contacts = Contacts
contact-stats-deepest = Le plus profond

contact-readout-gap = jeu
contact-readout-load = profondeur

contact-status-measuring = Mesure…
contact-status-measuring-hint = Les deux surfaces sont lues l’une contre l’autre
contact-status-remeasuring = Nouvelle mesure…
contact-status-remeasuring-hint = Un scan a bougé, donc les distances ont changé. La carte est relue.
contact-status-needs-second = Une lecture de contacts exige un second scan visible comme référence
contact-status-needs-second-hint = Ouvrez le scan antagoniste ou réaffichez-le, puis lancez la lecture
contact-probe-none = Aucun point de scan sous le pointeur ; survolez un point de l’un des scans puis appuyez sur P
contact-status-subject-unusable = Le scan dont traite cette lecture ne peut pas être mesuré pour l’instant
contact-status-subject-unusable-hint = Réaffichez-le ou laissez-le en maillage triangulaire, la lecture reprend
contact-status-antagonist-unusable = Le scan contre lequel on mesure ne peut pas être mesuré pour l’instant
contact-status-antagonist-unusable-hint = Réaffichez-le ou laissez-le en maillage triangulaire, la lecture reprend
contact-status-no-overlap = Les scans sont trop éloignés
contact-status-no-overlap-hint = Rien sur l’une ou l’autre surface n’était à portée de la lecture. Vérifiez qu’ils sont en occlusion.
contact-status-no-surface = L’un des deux scans n’a pas de surface à mesurer
contact-status-worker-failed = La mesure ne s’est pas terminée
contact-status-failed-hint = Relisez ; si cela échoue encore, la paire devra peut-être être réparée d’abord.
contact-retry = Relire

contact-opened = Lecture des contacts sur { $label }
contact-closed = Lecture des contacts fermée
help-section-contacts = Contacts occlusaux
help-hintline-contacts = Clic droit sur un calque · Afficher les contacts · curseur « rouge à » recolore · Échap ferme
help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites = Lire ses contacts occlusaux contre le scan antagoniste
help-hint-contacts-read-the-contact-depth-under-the-cursor = Lire la profondeur du contact sous le curseur, sur l’une ou l’autre arcade
help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded = Déplacer la profondeur à laquelle l’échelle atteint le rouge
help-hint-contacts-switch-between-marks-only-and-the-whole-approach = Basculer entre marques seules et toute l’approche
help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans = Fermer la lecture et retirer les marques des deux scans
help-hint-contacts-pin-the-depth-at-the-pointer = Épingler ou détacher la profondeur de contact au point sous le pointeur
contact-legend-gap = jeu jusqu’à { $mm } mm
contact-stats-balance = Surface par côté
contact-stats-balance-hover = Surface de contact divisée par la ligne médiane : avant / après la ligne
layer-menu-contacts-unavailable = Une lecture de contacts exige deux maillages triangulaires visibles : affichez ou ouvrez d’abord le scan antagoniste

contact-details = Détails
contact-details-hint = Les chiffres et la règle d’une couleur par contact
contact-details-close = Masquer les détails

load-units-ambiguous = Unités non vérifiées : le format déclare des mètres alors que les scanners exportent généralement des millimètres — { $suggestion }
load-units-suggest-meters = la taille suggère des mètres, il est donc environ 1000x plus petit qu’il ne devrait
load-units-suggest-millimeters = la taille suggère des nombres en millimètres, c’est ainsi qu’il a été lu
load-units-unclear = la taille ne tranche pas ; vérifiez avec une mesure connue

shell-preview-open = Ouvrir dans OccluView
shell-preview-fit-view = Ajuster la vue
shell-preview-wireframe = Maillage filaire

## Two-scene workspace and layer transfer.
workspace-scene-name = Scène { $number }
workspace-scenes = Scènes
workspace-scene-new = Créer une nouvelle scène
workspace-two-views = Deux vues
workspace-fullscreen = Afficher cette scène seule
workspace-divider = Largeur des scènes
workspace-drop-title = Choisir une scène
workspace-drop-description = Où ajouter ces fichiers ?
workspace-cancel = Annuler
workspace-close = Fermer la scène
workspace-close-title = Modifications non enregistrées
workspace-close-question = Enregistrer les modifications de { $scenes } ?
workspace-close-detail =
    Le non enregistré sera perdu.
    Attendez la fin des modifications en cours avant d’enregistrer. Ignorer les modifications ferme sans enregistrer.
workspace-discard-close = Ignorer et fermer
workspace-two-scene-limit = Cet espace de travail prend en charge deux scènes.
layers-row-drag-hint = Cliquez pour activer le calque ; faites-le glisser vers une autre scène pour le déplacer
workspace-layer-move-new-scene = Déplacer le calque vers une nouvelle scène
workspace-layer-move-scene = Déplacer le calque vers { $scene }

help-workspace-switch = Changer de scène active
help-workspace-drag = Déplacer un calque vers une autre scène ou créer une scène sur le bord gauche ou droit
help-workspace-divider = Ajuster la largeur des scènes ; Début rétablit des largeurs égales

workspace-wait-edit = Terminez ou annulez d’abord la modification dans les deux scènes.
workspace-wait-load = Attendez la fin du chargement des scènes.
workspace-wait-gesture = Terminez d’abord le geste de souris en cours.
workspace-history-order = Annulez d’abord les modifications ultérieures dans l’autre scène.
workspace-history-budget = L’historique d’annulation manque de place pour cette opération.
workspace-stale-target = La scène ou le calque n’est plus disponible.
workspace-close-dialog = Fermez d’abord la boîte de dialogue ouverte.
workspace-import-cancelled = Les imports en attente ont été annulés à la fermeture de leur scène.

## Align fit outcome messages.
align-fit-outdated =
    Scans modifiés
    Les scans ont changé pendant la correspondance
    relancez-la
align-fit-unsure =
    L’ajustement est incertain
    vérifiez-le sur la carte de chaleur
align-input-nonfinite =
    Saisie non valide
    Valeur numérique invalide : { $field } à la position { $index }.

layer-units-unverified = Unités non confirmées
layer-units-use-mm = Confirmer les millimètres (conserver l’échelle)
layer-units-use-meters = Confirmer les mètres (échelle ×1000)
layer-units-confirmed = Unités du calque confirmées. Annuler restaure l’interprétation précédente.
measure-units-unverified = Unités non confirmées : vérifiez le calque marqué avant d’utiliser les mesures.
layer-units-source-scope = S’applique à toutes les parties de cette source dans cette scène. Les autres scènes conservent leurs propres choix d’unités.
load-units-multiple = Les unités de plusieurs calques ne sont pas confirmées. Consultez le menu de chaque calque marqué.
load-material-color-ignored = La couleur de matériau du fichier OBJ n’est pas affichée ; le scan garde ses propres couleurs

## Startup notices, transfer and export diagnostics.

startup-failure-heading = Échec du démarrage
startup-fatal-title = OccluView n’a pas pu démarrer
startup-fatal-heading = OccluView n’a pas pu continuer.
startup-fatal-report-saved = Un rapport d’erreur a été enregistré dans :
startup-fatal-report-none = Aucun rapport d’erreur n’a pu être écrit.
startup-diagnostics-title = Diagnostic graphique d’OccluView
startup-diagnostics-saved = Le diagnostic graphique a été enregistré sous :
startup-diagnostics-none = Aucun rapport de diagnostic n’a pu être écrit.
startup-diagnostic-report-label = Rapport de diagnostic :
startup-native-path-peer-unsupported = La copie d’OccluView en cours d’exécution ne peut pas accepter les chemins de fichiers natifs. Fermez-la et rouvrez la copie mise à jour.
startup-native-path-handoff-unconfirmed = OccluView n’a pas confirmé la demande de fichiers natifs. Elle est peut-être déjà en file d’attente ; vérifiez la copie en cours avant de la fermer et de rouvrir la copie mise à jour.
crash-report-title = Rapport d’erreur OccluView
crash-report-version-label = version
crash-report-thread-label = thread
crash-report-location-label = emplacement
crash-report-non-string-payload = données de panique non textuelles
crash-report-unknown-location = emplacement inconnu
crash-report-unnamed-thread = sans nom

load-error-open-failed = Échec de l’ouverture
load-error-add-failed = Échec de l’ajout
detail-files-label = Fichiers :
detail-error-label = Erreur :
detail-layer-label = Calque :
detail-path-label = Chemin :
load-format-reader-failed = échec du lecteur de format
load-loader-start-failed-heading = Échec du démarrage du thread de chargement
load-scene-start-failed-heading = Impossible de démarrer la scène
load-loader-stopped = le chargeur de scènes s’est arrêté avant de renvoyer un résultat
edit-apply-failed-details-heading = Échec de la modification de la sélection multi-calques
repair-edit-failed-details-heading = Échec de la modification du calque

mesh-export-failed-details-heading = Échec de l’export du calque
mesh-export-unsupported-format-none = format d’export non pris en charge ; choisissez un fichier de sortie se terminant par .ply, .stl ou .obj
mesh-export-unsupported-format = format d’export non pris en charge .{ $extension } ; utilisez .ply, .stl ou .obj
mesh-export-invalid-action = l’export de calque a reçu une action qui n’est pas un export
mesh-export-layer-unavailable = le calque { $index } n’est plus disponible
mesh-export-identity-changed = l’identité du calque a changé avant l’export
export-units-unconfirmed = les unités d’un calque marqué ne sont pas confirmées, sa taille est donc inconnue. Confirmez les millimètres ou les mètres dans le menu de ce calque, puis enregistrez à nouveau
dialog-filter-stl-mesh = Maillage STL
dialog-filter-ply-mesh = Maillage PLY
dialog-filter-obj-mesh = Maillage OBJ
export-scene-error-mixed = un export de scène ne peut pas combiner des maillages triangulaires et des nuages de points ; exportez ces calques séparément
export-scene-error-too-many-vertices = la scène fusionnée a trop de sommets pour un seul maillage
export-scene-error-invalid = la scène fusionnée a échoué la validation du maillage
export-scene-failed-details-heading = Échec de l’export de la scène
export-layers-failed-summary = { $failed ->
    [one] Échec de l’export d’un calque
   *[other] Échec de { $failed } exports de calques
}
export-layers-failed-details-heading = Échec de l’export par lots des calques
export-too-many-collisions = trop de collisions de noms simultanées lors de l’export

workspace-scene-fallback = Scène
workspace-scene-create-failed = Impossible de créer une scène : { $detail }
workspace-scene-separate-viewport = La nouvelle scène nécessite une vue séparée.
workspace-transfer-same-scene = Choisissez une autre scène pour le calque.
workspace-transfer-viewport-in-use = Cette vue est déjà utilisée.
workspace-transfer-scene-id-in-use = Cette identité de scène est déjà utilisée.
workspace-transfer-commit-failed = L’historique de transfert n’a pas pu être validé ({ $detail }) ; annulation : { $rollback }
workspace-transfer-rollback-complete = terminée
workspace-transfer-empty = Choisissez au moins un calque à déplacer.
workspace-transfer-source-closed = La scène source n’est plus ouverte.
workspace-transfer-destination-closed = La scène cible n’est plus ouverte.
workspace-transfer-self = Une scène ne peut pas recevoir son propre calque.
workspace-transfer-layer-changed-scenes = Un calque a changé de scène avant l’application de l’historique de transfert.
workspace-transfer-already-in-destination = Un calque transféré existe déjà dans la destination.
workspace-transfer-source-layer-gone = Le calque source a disparu pendant le transfert.
workspace-transfer-payload-missing-layer = Le transfert a perdu un calque sélectionné.
workspace-transfer-layer-not-in-destination = Un calque transféré n’est plus dans la destination.
workspace-transfer-already-in-source = Un calque transféré existe déjà dans la source.
workspace-transfer-destination-layer-gone = Le calque de destination a disparu pendant l’annulation.
workspace-transfer-source-empty = La scène source n’a aucun calque à déplacer.
workspace-transfer-duplicate-layer = Un calque a été sélectionné plusieurs fois.
workspace-transfer-layer-missing = Un des calques sélectionnés n’est plus dans la scène source.
workspace-transfer-destination-contains-layer = La destination contient déjà un des calques sélectionnés.
workspace-transfer-destination-metadata-missing = Les métadonnées de la destination créée ne sont pas disponibles.
workspace-transfer-restore-failed = Impossible de restaurer la scène de destination : { $detail }
workspace-transfer-history-changed = L’entrée d’historique de transfert a changé pendant la navigation.
workspace-transfer-rekey-failed = { $detail } ; annulation : { $rollback }

render-failed-details-heading = Échec du rendu
gpu-failed-details-heading = erreur wgpu non capturée

update-check-worker-stopped = Le processus de vérification des mises à jour s’est arrêté inopinément.
update-download-worker-stopped = Le processus de téléchargement de la mise à jour s’est arrêté inopinément.
update-no-download-dir = Aucun dossier privé n’est disponible pour le téléchargement.
update-download-start-failed = Impossible de lancer le téléchargement de la mise à jour : { $detail }
