def make_label(parts, sep):
    class Label:
        def render(self, parts, sep):
            text = ""
            index = 0
            while index < len(parts):
                text = text + parts[index].upper() + sep
                index = index + 1
            return text.strip(sep)

    return Label
