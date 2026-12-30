"""Guard projection rewrites against similarly spelled unrelated view code."""
import unittest

from linked_store import project_view


class ViewProjection(unittest.TestCase):
    def test_presence_only_for_optional_carriers(self):
        source = ('            selected: None,\n'
                  'if self.selected == None { "self.selected != None" }\n'
                  'if self.selected != None { self.other == None }')
        fields = {"selected": "serde_json::Value"}
        cell = dict(name="selected")
        self.assertEqual(project_view(source, "", fields, [cell]), source)
        cell["optional"] = True
        self.assertEqual(project_view(source, "", fields, [cell]),
                         '            selected: serde_json::Value::Null,\n'
                         'if self.selected.is_null() { "self.selected != None" }\n'
                         'if !self.selected.is_null() { self.other == None }')

    def test_inner_projection_needs_both_dto_types_and_consistent_bindings(self):
        source = ('self.rows.iter().flat_map(|post| { vec![View::col().children('
                  'post.entries.iter().map(|item| { View::text('
                  'item["title"].as_str().unwrap_or_default().to_string()) })')
        helpers = ("pub struct Post {\n    pub entries: Vec<Entry>,\n}\n"
                   "pub struct Entry {\n    pub title: String,\n}\n")
        cells = [dict(name="rows", elements=dict(fields=[dict(kind="list", name="entries")]))]
        fields = {"rows": "Vec<Post>"}
        adapted = project_view(source, helpers, fields, cells)
        self.assertIn('View::text(item.title.clone())', adapted)
        for code, models in [
                (source.replace("|post|", "|other|"), helpers),
                (source.replace("|item|", "|other|"), helpers),
                (source, helpers.replace("title: String", "title: i32")),
                (source, helpers.replace("Vec<Entry>", "Vec<serde_json::Value>"))]:
            self.assertEqual(project_view(code, models, fields, cells), code)
