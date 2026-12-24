//! A paragraph of a mail that goes into a project.

use super::*;

impl Walk {
    /// What the project keeps of the conversations that were added to it.
    fn kept(&mut self, project: &str) -> Vec<Value> {
        let input = json!({ "projectId": project });
        let bindings = self.call("projects.project.get", input)["bindings"].take();
        let mut all = bindings.as_array().unwrap().clone();
        all.retain(|one| one["communication"]["anchor"]["kind"] == "mailPart");
        all.iter()
            .map(|one| one["communication"]["anchor"]["quote"]["exact"].clone())
            .collect()
    }
    /// Takes the dialog that is open to its end, into a project.
    fn goes_into_project(&mut self, name: &str) {
        self.tour.wait("collect-into");
        self.choose("collect-into", name);
        self.tour.pass(Duration::from_millis(300));
    }

    pub fn evidence(&mut self) {
        let name = format!("Rollout {}", self.mark);
        let made = self.call("projects.project.create", json!({ "title": name }));
        let project = made["id"].as_str().unwrap().to_owned();

        // One of several paragraphs is chosen in a menu.
        self.open("Lunch on Thursday?");
        self.tour.wait("evidence 0");
        self.tour.hover("evidence 0");
        self.tour.pass(Duration::from_millis(900));
        self.tour.shot("evidence-offer");
        self.tour.click("evidence 0");
        self.tour.wait("paragraph 1");
        self.tour.pass(Duration::from_millis(400));
        self.tour.shot("evidence-paragraphs");
        self.tour.click("paragraph 1");
        self.goes_into_project(&name);
        self.tour.shot("evidence-dialog");
        self.tour.click("confirm");
        self.tour.wait_gone("confirm");
        self.tour.pass(Duration::from_millis(400));
        self.tour.shot("evidence-added");
        let asked = "are you in the office on Thursday? The new place around the corner is open.";
        assert_eq!(self.kept(&project), [json!(asked)]);
        self.back();

        // The place in a body that was laid out has to be the one the workspace counts.
        self.open("The numbers for November");
        self.press("evidence 0", "paragraph 2");
        self.tour.shot("evidence-laid-out");
        self.tour.click("paragraph 1");
        self.goes_into_project(&name);
        self.tour.click("confirm");
        self.tour.wait_gone("confirm");
        let kept = self.kept(&project);
        let of_table = |one: &Value| {
            one.as_str()
                .unwrap()
                .starts_with("the figures for November")
        };
        assert!(kept.len() == 2 && kept.iter().any(of_table), "{kept:?}");
        self.back();

        // A mail that says one thing asks for the project at once.
        self.open("Fwd: The attached message");
        self.press("evidence 0", "collect-into");
        self.tour.shot("evidence-only");
        self.tour.keys("escape");
        self.tour.wait_gone("confirm");
        assert_eq!(self.kept(&project).len(), 2);
        self.back();

        let input = json!({ "projectId": project });
        let version = self.call("projects.project.archive", input)["version"].take();
        let input = json!({ "projectId": project, "expectedVersion": version });
        self.call("projects.project.remove", input);
    }
}
