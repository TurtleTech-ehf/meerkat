;;; export.el --- Write Org pages as reStructuredText for Sphinx -*- lexical-binding: t; -*-

;; org.py runs this file:
;;
;;   emacs -Q --batch --load export.el --funcall meerkat-export OX-RST FROM TO PAGE...
;;
;; OX-RST is the file of the converter.  A PAGE is the path of an Org file below the
;; directory FROM, and its text goes to the same path below the directory TO.  A page that
;; fails does not stop the others, but it fails the run.
;;
;; Links between pages are Org file links.  These link types write the roles of Sphinx:
;;
;;   [[py:json.loads]]                  :py:obj:`json.loads`
;;   [[rust:struct:eb_stack::Plan]]     :rust:struct:`eb_stack::Plan`
;;   [[zig:zig_common.proc.run]]        :zig:obj:`zig_common.proc.run`
;;   [[autodoc:zig_common.proc]]        :zig:autodoc:`zig_common.proc`
;;   [[site:eb-local:howto/index]]      :external+eb-local:doc:`howto/index`
;;   [[man:bwrap(1)]]                   :manpage:`bwrap(1)`
;;   [[term:EESSI]]                     :term:`EESSI`
;;   [[ref:a-label]]                    :ref:`a-label`
;;
;; Citations write the roles of sphinxcontrib-bibtex, and #+print_bibliography: its list:
;;
;;   [cite:@one;@two]                   :cite:p:`one,two`
;;   [cite/t:@one]                      :cite:t:`one`
;;
;; A block of dot code with a :file header argument is drawn by Graphviz, and the page shows
;; the picture.

(require 'cl-lib)
(require 'oc)
(require 'org)
(require 'ox)

(set-language-environment "UTF-8")
(setq enable-local-variables :safe
      org-export-with-author nil
      org-export-with-date nil
      org-export-with-section-numbers nil
      org-export-with-toc nil
      ;; EESSI_USER_INSTALL is a name.  Only a_{b} and a^{b} raise or lower a text.
      org-export-with-sub-superscripts '{})
;; Source blocks are shown as their header arguments say, and never run.  Only Graphviz
;; draws what it can, see `meerkat-draw'.
(push '(:eval . "never-export") org-babel-default-header-args)
(push '(:eval . "never-export") org-babel-default-inline-header-args)

;; The converter calls functions of Org 9.7, and Emacs 29 comes with Org 9.6.
(pcase-dolist
    (`(,name . ,definition)
     `((org-element-type-p
        . ,(lambda (node types) (and (memq (org-element-type node) (ensure-list types)) t)))
       (org-element-parent . ,(lambda (node) (org-element-property :parent node)))
       (org-element-begin . ,(lambda (node) (org-element-property :begin node)))
       (org-element-parent-element
        . ,(lambda (node) (org-element-lineage node org-element-all-elements)))
       (org-element-extract . org-element-extract-element)))
  (unless (fboundp name) (defalias name definition)))
(when (version< (org-version) "9.7")
  (advice-add 'org-element-lineage :filter-args
              (lambda (args)
                (if (cadr args) `(,(car args) ,(ensure-list (cadr args)) ,@(cddr args)) args))))

(defun meerkat-role (role target text)
  "The Sphinx ROLE for TARGET, with TEXT to show when there is one.
A role holds no other markup, so TEXT loses its quotes."
  (let ((text (replace-regexp-in-string "``" "" (or text ""))))
    (if (member text (list "" target))
        (format ":%s:`%s`" role target)
      (format ":%s:`%s <%s>`" role text target))))

(pcase-dolist
    (`(,type . ,role)
     '(("py" . "py:obj") ("zig" . "zig:obj") ("autodoc" . "zig:autodoc")
       ("man" . "manpage") ("term" . "term") ("ref" . "ref")
       ;; The path begins with the kind of the item, or with the site that has the page.
       ("rust" . "rust:%s") ("site" . "external+%s:doc")))
  (org-link-set-parameters
   type :export
   (lambda (path text _backend &optional _info)
     (cond ((not (string-search "%s" role))
            (meerkat-role role path text))
           ((string-match "\\`\\([^:]+\\):\\([^:].*\\)\\'" path)
            (meerkat-role (format role (match-string 1 path)) (match-string 2 path) text))
           ;; rust:anyhow::Error names no kind.
           (t (meerkat-role (format role "any") path text))))))

(org-cite-register-processor 'meerkat
  :cite-styles '(("text" "t") ("nil"))
  :export-citation
  (lambda (citation style _backend _info)
    (format ":cite:%s:`%s`" (if (member (car style) '("text" "t")) "t" "p")
            (string-join (org-cite-get-references citation t) ",")))
  :export-bibliography (lambda (&rest _) ".. bibliography::\n   :all:\n"))
(push '(rst meerkat) org-cite-export-processors)

(defun meerkat-file-link (link text info)
  "The role of Sphinx for a LINK to a file, or nil when another link or an image is meant."
  (when (and (equal (org-element-property :type link) "file")
             (not (org-export-inline-image-p link (plist-get info :rst-inline-image-rules))))
    (let* ((path (org-element-property :path link))
           (place (org-element-property :search-option link))
           (kind (file-name-extension path)))
      (cond ((and place (string-prefix-p "#" place))
             (meerkat-role "ref" (substring place 1) text))
            ((member kind '("org" "md" "rst"))
             (meerkat-role "doc" (file-name-sans-extension path) text))
            ((and kind (not (equal kind "html")))
             (meerkat-role "download" path text))))))

(defun meerkat-anonymous-link (link)
  "LINK with an address and without a name, so that two pages of one name do not clash."
  (if (and link (string-suffix-p ">`_" link)) (concat link "_") link))

(defun meerkat-raised-text (write part contents info)
  "Let WRITE put a raised or lowered PART into the text, and keep the blank behind it.
ox-rst ends a part with a backslash, so that a letter can follow at once.  It would hide a
blank or a line break as well."
  (let ((text (funcall write part contents info))
        (next (org-export-get-next-element part info)))
    (if (or (< 0 (or (org-element-property :post-blank part) 0))
            (and (stringp next) (string-match-p "\\`[ \n]" next)))
        (replace-regexp-in-string "\\\\\\'" "" text)
      text)))

(defun meerkat-table-row (write row contents info)
  "Let WRITE put a ROW into the table that is the only one there.
A row between two borders counts as a rule in ox-rst, and a rule has no cells."
  (let ((borders (symbol-function 'org-export-table-cell-borders)))
    (cl-letf (((symbol-function 'org-export-table-cell-borders)
               (lambda (cell info)
                 (if cell (remq 'bottom (funcall borders cell info)) '(top bottom)))))
      (funcall write row contents info))))

(defun meerkat-no-contents (options _backend)
  "OPTIONS of a page without a list of its headings, which the theme shows beside the page."
  (plist-put options :with-toc nil))

(defun meerkat-fill-template (template alist)
  "Fill `%key' placeholders in TEMPLATE from ALIST in one pass.
`org-fill-template' replaces one key at a time, so a literal `%eval' inside a
source block body (such as Fortran `plan%eval_jacobian') is rewritten by the
`:eval' header argument."
  (let* ((case-fold-search nil)
         (entries (sort (copy-sequence alist)
                        (lambda (a b) (> (length (car a)) (length (car b))))))
         (re (and entries (concat "%" (regexp-opt (mapcar #'car entries))))))
    (if re
        (replace-regexp-in-string
         re
         (lambda (match)
           (or (cdr (assoc (substring match 1) entries)) ""))
         template t t)
      template)))

(defun meerkat-resolve (tree _backend _info)
  "TREE with the texts that Org 9.7 reads only when asked for."
  (when (fboundp 'org-element-properties-resolve)
    (org-element-map tree t
      (lambda (node) (unless (stringp node) (org-element-properties-resolve node t) nil))))
  tree)

(defvar meerkat-output nil "The directory of the written pages.")
(defvar meerkat-place "" "The directory of the page below it, with a slash at the end.")

(defun meerkat-draw (_backend)
  "Draw the dot blocks that name a file, and show the picture in their place.
The keywords above a block, such as its caption, belong to the picture then."
  (goto-char (point-min))
  (let ((case-fold-search t))
    (while (re-search-forward "^[ \t]*#\\+begin_src +dot .*:file +\\([^ \n]+\\)" nil t)
      (let* ((name (concat "_figures/" meerkat-place (file-name-base (match-string 1)) ".svg"))
             (picture (expand-file-name name meerkat-output))
             (block (org-element-at-point)))
        (org-babel-remove-result)
        (make-directory (file-name-directory picture) t)
        (with-temp-buffer
          (insert (org-element-property :value block))
          (unless (eq 0 (call-process-region
                         nil nil "dot" t t nil "-Tsvg" "-Gbgcolor=transparent"
                         "-Gfontname=sans-serif" "-Nfontname=sans-serif"
                         "-Efontname=sans-serif" "-o" picture))
            (error "Graphviz: %s" (string-trim (buffer-string)))))
        (goto-char (org-element-property :post-affiliated block))
        (delete-region (point) (save-excursion (re-search-forward "^[ \t]*#\\+end_src.*\n?")))
        (insert "#+attr_rst: :class drawing\n[[file:/" name "]]\n")))))

(defvar meerkat-description ""
  "What the page is about, for search engines.")

(defun meerkat-page (text _backend info)
  "TEXT of a page, with the name of its source on top and the description below."
  (concat ".. Written by meerkat from "
          (file-name-nondirectory (plist-get info :input-file))
          "\n\n" text
          (unless (string-empty-p meerkat-description)
            (concat "\n.. meta::\n   :description: " meerkat-description "\n"))))

(defun meerkat-export ()
  "Write the pages that the command line names."
  (pcase-let ((`(,ox-rst ,from ,to . ,pages) command-line-args-left)
              (failed 0))
    ;; The name of the file without a suffix would load an old compiled one.
    (load (expand-file-name ox-rst) nil t t)
    ;; A literal of reStructuredText shows a backslash, so nothing in it is escaped.
    (setq org-rst-text-markup-alist
          (append '((code . "``%s``") (verbatim . "``%s``")) org-rst-text-markup-alist))
    (advice-add 'org-fill-template :override #'meerkat-fill-template)
    (advice-add 'org-rst-link :before-until #'meerkat-file-link)
    (advice-add 'org-rst-link :filter-return #'meerkat-anonymous-link)
    (advice-add 'org-rst-math-block :around #'meerkat-raised-text)
    (advice-add 'org-rst-table-row :around #'meerkat-table-row)
    (add-to-list 'org-export-before-processing-functions #'meerkat-draw)
    (add-to-list 'org-export-filter-options-functions #'meerkat-no-contents)
    (add-to-list 'org-export-filter-parse-tree-functions #'meerkat-resolve)
    (add-to-list 'org-export-filter-final-output-functions #'meerkat-page)
    (message "Org %s" (org-version))
    (dolist (page pages)
      (condition-case reason
          (let ((rst (expand-file-name (concat (file-name-sans-extension page) ".rst") to)))
            (make-directory (file-name-directory rst) t)
            (with-current-buffer (find-file-noselect (expand-file-name page from))
              (let ((meerkat-description
                     (string-join (cdar (org-collect-keywords '("DESCRIPTION"))) " "))
                    (meerkat-output (expand-file-name to))
                    (meerkat-place (or (file-name-directory page) "")))
                (org-export-to-file 'rst rst))
              (kill-buffer)))
        (error
         (cl-incf failed)
         (message "%s: %s" page (error-message-string reason)))))
    (kill-emacs (min failed 1))))
