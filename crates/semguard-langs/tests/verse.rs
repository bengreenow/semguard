#![cfg(feature = "verse")]
use semguard_lang::Frontend as _;
use semguard_langs::verse::Frontend;

#[test]
fn summarizes_verse_modules_classes_functions_using_and_comments() {
    let src = r"
using { /Fortnite.com/Devices }
using { /Verse.org/Simulation }

# Handles player scoring
score_manager<public> := class(creative_device):
    var TotalScore:int = 0

    <# Add points safely #>
    AddPoints<public>(Points:int)<decides><transacts>:int =
        Points > 0
        set TotalScore = TotalScore + Points
        NotifyHud(TotalScore)
        TotalScore
";
    let summary = Frontend::summarize(src);
    assert!(summary.decls.iter().any(|d| d.name == "score_manager"));
    assert!(summary.decls.iter().any(|d| d.name == "AddPoints"));
    assert!(summary.refs.iter().any(|r| r.path == ["NotifyHud"]));
    assert!(
        summary
            .imports
            .iter()
            .any(|i| i.path == ["Fortnite", "com", "Devices"])
    );
    assert_eq!(summary.comments.len(), 2);
}
