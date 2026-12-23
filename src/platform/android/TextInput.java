package com.limitlesssoft.limitlessui;

import android.app.Activity;
import android.os.Build;
import android.text.Editable;
import android.text.Selection;
import android.text.SpannableStringBuilder;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import java.nio.charset.StandardCharsets;

/**
 * What an on-screen keyboard types into: an invisible view that holds a copy
 * of the focused text field's text and tells Rust (keyboard.rs) what the
 * keyboard makes of it.
 *
 * tools/android-java.sh compiles this into text_input.dex, which the library
 * contains, so apps need no Java of their own. Run it after changing this.
 */
final class TextInput extends View {
    /** The keyboard changed copy {@code number}. Positions are in UTF-16 units. */
    private static native void changed(int number, byte[] text, int start, int end);

    /** A key to pass on: one of the KEY_ constants. */
    private static native void key(int key);

    /** The keyboard came, went or changed size. */
    private static native void moved();

    // The same in keyboard.rs.
    private static final int KEY_DONE = 0;
    private static final int KEY_UP = 1;
    private static final int KEY_DOWN = 2;
    private static final int KEY_TAB = 3;
    private static final int KEY_SELECT_ALL = 4;
    private static final int KEY_CUT = 5;
    private static final int KEY_COPY = 6;
    private static final int KEY_PASTE = 7;
    private static final int KEY_UNDO = 8;
    private static final int KEY_REDO = 9;

    /** Longer texts are not handed to the keyboard whole: Android limits it. */
    private static final int MAX_EXTRACTED = 100_000;
    private static final int TRIES = 10;
    private static final int RETRY_MS = 50;

    /** Only touched on the UI thread, like everything below. */
    private static TextInput view;

    private final InputMethodManager manager;
    /** Whether a text field has focus. */
    private boolean active;
    private int number;
    private String text = "";
    private int start;
    private int end;
    private int type;
    private int options;

    private TextInput(Activity activity) {
        super(activity);
        manager = activity.getSystemService(InputMethodManager.class);
        setFocusable(true);
        setFocusableInTouchMode(true);
        if (Build.VERSION.SDK_INT >= 26) {
            setDefaultFocusHighlightEnabled(false);
        }
    }

    /** Give the keyboard copy {@code number}, and with {@code open} show it. */
    static void edit(final Activity activity, final int number, final byte[] text, final int start,
            final int end, final int type, final int options, final boolean open) {
        activity.runOnUiThread(new Runnable() {
            @Override public void run() {
                if (view == null || view.getContext() != activity) {
                    view = new TextInput(activity);
                    activity.addContentView(view, new ViewGroup.LayoutParams(1, 1));
                }
                view.set(number, new String(text, StandardCharsets.UTF_8), start, end, type, options);
                if (open) {
                    view.open(TRIES);
                }
            }
        });
    }

    /** Hide the keyboard; without {@code active}, no text field has focus any more. */
    static void hide(final Activity activity, final boolean active) {
        activity.runOnUiThread(new Runnable() {
            @Override public void run() {
                if (view == null) {
                    return;
                }
                view.manager.hideSoftInputFromWindow(view.getWindowToken(), 0);
                if (!active) {
                    view.active = false;
                    view.manager.restartInput(view);
                }
            }
        });
    }

    private void set(int number, String text, int start, int end, int type, int options) {
        this.active = true;
        this.number = number;
        this.text = text;
        this.start = start;
        this.end = end;
        this.type = type;
        this.options = options;
        requestFocus();
        manager.restartInput(this);
    }

    /** Android refuses until it knows about our focus, which takes a moment. */
    private void open(final int tries) {
        if (!active || manager.showSoftInput(this, 0) || tries == 0) {
            return;
        }
        postDelayed(new Runnable() {
            @Override public void run() {
                open(tries - 1);
            }
        }, RETRY_MS);
    }

    @Override public boolean onCheckIsTextEditor() {
        return active;
    }

    @Override public WindowInsets onApplyWindowInsets(WindowInsets insets) {
        moved();
        return super.onApplyWindowInsets(insets);
    }

    @Override public InputConnection onCreateInputConnection(EditorInfo info) {
        if (!active) {
            return null;
        }
        info.inputType = type;
        info.imeOptions = options;
        info.initialSelStart = start;
        info.initialSelEnd = end;
        if (Build.VERSION.SDK_INT >= 30) {
            info.setInitialSurroundingText(text);
        }
        Connection connection = new Connection(number, text, start, end);
        info.initialCapsMode = connection.getCursorCapsMode(type);
        return connection;
    }

    /**
     * One copy of the text. It keeps its number and its own text, so what a
     * keyboard still sends after the next copy was made is told apart.
     */
    private final class Connection extends BaseInputConnection {
        private final int number;
        private final Editable editable;
        /** Changes come in batches; only their result is reported. */
        private int batch;
        private String lastText;
        private int lastStart;
        private int lastEnd;

        Connection(int number, String text, int start, int end) {
            super(TextInput.this, true);
            this.number = number;
            editable = new SpannableStringBuilder(text);
            Selection.setSelection(editable, Math.min(start, text.length()), Math.min(end, text.length()));
            lastText = text;
            lastStart = start;
            lastEnd = end;
        }

        @Override public Editable getEditable() {
            return editable;
        }

        @Override public boolean beginBatchEdit() {
            batch++;
            return true;
        }

        @Override public boolean endBatchEdit() {
            if (batch > 0) {
                batch--;
            }
            report();
            return batch > 0;
        }

        private void report() {
            // The first calls come while the superclass is being set up.
            if (batch > 0 || editable == null) {
                return;
            }
            String now = editable.toString();
            int start = Selection.getSelectionStart(editable);
            int end = Selection.getSelectionEnd(editable);
            manager.updateSelection(TextInput.this, start, end,
                    getComposingSpanStart(editable), getComposingSpanEnd(editable));
            if (start == lastStart && end == lastEnd && now.equals(lastText)) {
                return;
            }
            lastText = now;
            lastStart = start;
            lastEnd = end;
            // Android may make a new connection at any time, e.g. when the
            // app comes back from the background: go on from here then.
            if (number == TextInput.this.number) {
                TextInput.this.text = now;
                TextInput.this.start = start;
                TextInput.this.end = end;
            }
            changed(number, now.getBytes(StandardCharsets.UTF_8), start, end);
        }

        @Override public boolean setSelection(int start, int end) {
            boolean ok = super.setSelection(start, end);
            report();
            return ok;
        }

        @Override public boolean setComposingRegion(int start, int end) {
            boolean ok = super.setComposingRegion(start, end);
            report();
            return ok;
        }

        @Override public ExtractedText getExtractedText(ExtractedTextRequest request, int flags) {
            if (editable.length() > MAX_EXTRACTED) {
                return null;
            }
            ExtractedText out = new ExtractedText();
            out.text = editable.toString();
            out.partialStartOffset = -1;
            out.partialEndOffset = -1;
            out.selectionStart = Selection.getSelectionStart(editable);
            out.selectionEnd = Selection.getSelectionEnd(editable);
            return out;
        }

        @Override public boolean performEditorAction(int action) {
            key(KEY_DONE);
            return true;
        }

        @Override public boolean performContextMenuAction(int id) {
            if (id == android.R.id.selectAll) {
                key(KEY_SELECT_ALL);
            } else if (id == android.R.id.cut) {
                key(KEY_CUT);
            } else if (id == android.R.id.copy) {
                key(KEY_COPY);
            } else if (id == android.R.id.paste || id == android.R.id.pasteAsPlainText) {
                key(KEY_PASTE);
            } else if (id == android.R.id.undo) {
                key(KEY_UNDO);
            } else if (id == android.R.id.redo) {
                key(KEY_REDO);
            } else {
                return false;
            }
            return true;
        }

        /** Some keyboards press keys for Backspace, Enter and the arrows. */
        @Override public boolean sendKeyEvent(KeyEvent event) {
            if (event.getAction() != KeyEvent.ACTION_DOWN) {
                return true;
            }
            int start = Selection.getSelectionStart(editable);
            int end = Selection.getSelectionEnd(editable);
            int from = Math.min(start, end);
            int to = Math.max(start, end);
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_DEL:
                    if (from != to) {
                        commitText("", 1);
                    } else {
                        deleteSurroundingTextInCodePoints(1, 0);
                    }
                    break;
                case KeyEvent.KEYCODE_FORWARD_DEL:
                    if (from != to) {
                        commitText("", 1);
                    } else {
                        deleteSurroundingTextInCodePoints(0, 1);
                    }
                    break;
                case KeyEvent.KEYCODE_ENTER:
                case KeyEvent.KEYCODE_NUMPAD_ENTER:
                    if ((options & EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0) {
                        commitText("\n", 1);
                    } else {
                        key(KEY_DONE);
                    }
                    break;
                case KeyEvent.KEYCODE_DPAD_LEFT:
                    if (from != to) {
                        setSelection(from, from);
                    } else if (from > 0) {
                        int at = Character.offsetByCodePoints(editable, from, -1);
                        setSelection(at, at);
                    }
                    break;
                case KeyEvent.KEYCODE_DPAD_RIGHT:
                    if (from != to) {
                        setSelection(to, to);
                    } else if (to < editable.length()) {
                        int at = Character.offsetByCodePoints(editable, to, 1);
                        setSelection(at, at);
                    }
                    break;
                case KeyEvent.KEYCODE_DPAD_UP:
                    key(KEY_UP);
                    break;
                case KeyEvent.KEYCODE_DPAD_DOWN:
                    key(KEY_DOWN);
                    break;
                case KeyEvent.KEYCODE_TAB:
                    key(KEY_TAB);
                    break;
                default:
                    int c = event.getUnicodeChar();
                    if (c == 0) {
                        return false;
                    }
                    commitText(new String(Character.toChars(c)), 1);
            }
            return true;
        }
    }
}
