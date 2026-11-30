package nrojvm.host;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public final class RunnerJson {
    private RunnerJson() {}

    public static String esc(String s) {
        if (s == null) return "";
        StringBuilder sb = new StringBuilder(s.length() + 16);
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"': sb.append("\\\""); break;
                case '\\': sb.append("\\\\"); break;
                case '\b': sb.append("\\b"); break;
                case '\f': sb.append("\\f"); break;
                case '\n': sb.append("\\n"); break;
                case '\r': sb.append("\\r"); break;
                case '\t': sb.append("\\t"); break;
                default:
                    if (c < 0x20) {
                        sb.append(String.format("\\u%04x", (int) c));
                    } else {
                        sb.append(c);
                    }
            }
        }
        return sb.toString();
    }

    public static String quote(String s) {
        return "\"" + esc(s) + "\"";
    }

    @SuppressWarnings("unchecked")
    public static String encode(Object v) {
        if (v == null) return "null";
        if (v instanceof String) return quote((String) v);
        if (v instanceof Number || v instanceof Boolean) return v.toString();
        if (v instanceof Map<?, ?>) {
            StringBuilder sb = new StringBuilder("{");
            boolean first = true;
            for (Map.Entry<?, ?> e : ((Map<?, ?>) v).entrySet()) {
                if (!first) sb.append(',');
                first = false;
                sb.append(quote(String.valueOf(e.getKey()))).append(':').append(encode(e.getValue()));
            }
            return sb.append('}').toString();
        }
        if (v instanceof Iterable<?>) {
            StringBuilder sb = new StringBuilder("[");
            boolean first = true;
            for (Object item : (Iterable<?>) v) {
                if (!first) sb.append(',');
                first = false;
                sb.append(encode(item));
            }
            return sb.append(']').toString();
        }
        if (v instanceof long[]) {
            long[] arr = (long[]) v;
            StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < arr.length; i++) {
                if (i > 0) sb.append(',');
                sb.append(arr[i]);
            }
            return sb.append(']').toString();
        }
        if (v instanceof int[]) {
            int[] arr = (int[]) v;
            StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < arr.length; i++) {
                if (i > 0) sb.append(',');
                sb.append(arr[i]);
            }
            return sb.append(']').toString();
        }
        if (v instanceof Object[]) {
            Object[] arr = (Object[]) v;
            StringBuilder sb = new StringBuilder("[");
            for (int i = 0; i < arr.length; i++) {
                if (i > 0) sb.append(',');
                sb.append(encode(arr[i]));
            }
            return sb.append(']').toString();
        }
        return quote(String.valueOf(v));
    }

    public static Map<String, String> parseFlatObject(String json) {
        Map<String, String> out = new LinkedHashMap<>();
        if (json == null) return out;
        int[] pos = new int[]{0};
        skipWs(json, pos);
        if (pos[0] >= json.length() || json.charAt(pos[0]) != '{') return out;
        pos[0]++;
        while (pos[0] < json.length()) {
            int before = pos[0];
            skipWs(json, pos);
            if (pos[0] < json.length() && json.charAt(pos[0]) == '}') {
                pos[0]++;
                break;
            }
            String key = readVal(json, pos);
            skipWs(json, pos);
            if (pos[0] < json.length() && json.charAt(pos[0]) == ':') pos[0]++;
            skipWs(json, pos);
            String val = readVal(json, pos);
            if (!key.isEmpty()) out.put(key, val);
            skipWs(json, pos);
            if (pos[0] < json.length() && json.charAt(pos[0]) == ',') pos[0]++;
            if (pos[0] <= before) pos[0]++;
        }
        return out;
    }

    private static void skipWs(String s, int[] pos) {
        while (pos[0] < s.length() && s.charAt(pos[0]) <= ' ') pos[0]++;
    }

    private static String readVal(String s, int[] pos) {
        skipWs(s, pos);
        if (pos[0] >= s.length()) return "";
        char c = s.charAt(pos[0]);
        if (c == '"') return readStr(s, pos);
        if (c == '[') return readBracket(s, pos, '[', ']');
        if (c == '{') return readBracket(s, pos, '{', '}');
        int start = pos[0];
        while (pos[0] < s.length()) {
            char ch = s.charAt(pos[0]);
            if (ch == ',' || ch == '}' || ch == ']' || ch == ':' || ch <= ' ') break;
            pos[0]++;
        }
        String raw = s.substring(start, pos[0]).trim();
        return "null".equals(raw) ? "" : raw;
    }

    private static String readStr(String s, int[] pos) {
        pos[0]++;
        StringBuilder sb = new StringBuilder();
        while (pos[0] < s.length()) {
            char c = s.charAt(pos[0]++);
            if (c == '"') break;
            if (c == '\\' && pos[0] < s.length()) {
                char esc = s.charAt(pos[0]++);
                switch (esc) {
                    case '"': sb.append('"'); break;
                    case '\\': sb.append('\\'); break;
                    case '/': sb.append('/'); break;
                    case 'b': sb.append('\b'); break;
                    case 'f': sb.append('\f'); break;
                    case 'n': sb.append('\n'); break;
                    case 'r': sb.append('\r'); break;
                    case 't': sb.append('\t'); break;
                    case 'u':
                        if (pos[0] + 4 <= s.length()) {
                            String hex = s.substring(pos[0], pos[0] + 4);
                            pos[0] += 4;
                            try { sb.append((char) Integer.parseInt(hex, 16)); } catch (Exception ignored) {}
                        }
                        break;
                    default: sb.append(esc);
                }
            } else {
                sb.append(c);
            }
        }
        return sb.toString();
    }

    private static String readBracket(String s, int[] pos, char open, char close) {
        int start = pos[0];
        int depth = 0;
        boolean inStr = false;
        while (pos[0] < s.length()) {
            char c = s.charAt(pos[0]++);
            if (inStr) {
                if (c == '\\' && pos[0] < s.length()) pos[0]++;
                else if (c == '"') inStr = false;
            } else {
                if (c == '"') inStr = true;
                else if (c == open) depth++;
                else if (c == close) {
                    depth--;
                    if (depth <= 0) break;
                }
            }
        }
        return s.substring(start, pos[0]);
    }

    public static List<String> parseStringArray(String raw) {
        List<String> list = new ArrayList<>();
        if (raw == null) return list;
        String t = raw.trim();
        if (t.startsWith("[")) {
            int[] pos = new int[]{1};
            while (pos[0] < t.length()) {
                int before = pos[0];
                skipWs(t, pos);
                if (pos[0] < t.length() && t.charAt(pos[0]) == ']') break;
                String v = readVal(t, pos);
                if (!v.isEmpty()) list.add(v);
                skipWs(t, pos);
                if (pos[0] < t.length() && t.charAt(pos[0]) == ',') pos[0]++;
                if (pos[0] <= before) pos[0]++;
            }
        } else if (!t.isEmpty()) {
            for (String p : t.split("[,;\\s]+")) {
                if (!p.trim().isEmpty()) list.add(p.trim());
            }
        }
        return list;
    }
}
