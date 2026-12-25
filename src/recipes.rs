//! The recipes the smiths have learned (`formulas.gst`, hardcore
//! `formulas.gsh`), those they know from the start, and what a recipe makes
//! from which ingredients.

use std::path::Path;

use crate::arz::normalize;
use crate::game::GameData;
use crate::{Error, Result};

/// The recipes learned so far, as database records of the blueprints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recipes {
    pub learned: Vec<String>,
}

impl Recipes {
    /// Name of the recipe file for softcore or hardcore characters.
    pub fn file_name(hardcore: bool) -> &'static str {
        if hardcore { "formulas.gsh" } else { "formulas.gst" }
    }

    /// Reads a recipe file.
    pub fn open(path: &Path) -> Result<Self> {
        let data = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        Self::parse(&data, &path.display().to_string())
    }

    /// Reads the content of a recipe file: keys with their values, in plain bytes.
    pub fn parse(data: &[u8], file: &str) -> Result<Self> {
        let mut rest = data;
        let mut learned = Vec::new();
        while !rest.is_empty() {
            let key = string(&mut rest, file)?;
            match key.as_str() {
                "begin_block" | "end_block" | "formulasVersion" | "numEntries" | "formulaRead" => {
                    number(&mut rest, file)?;
                }
                "expansionStatus" => {
                    take(&mut rest, 1, file)?;
                }
                "itemName" => learned.push(string(&mut rest, file)?),
                _ => return Err(Error::format(file, "not a recipe file")),
            }
        }
        Ok(Self { learned })
    }
}

fn take<'a>(rest: &mut &'a [u8], len: usize, file: &str) -> Result<&'a [u8]> {
    let (head, tail) = rest
        .split_at_checked(len)
        .ok_or_else(|| Error::format(file, "unexpected end of a recipe file"))?;
    *rest = tail;
    Ok(head)
}

fn number(rest: &mut &[u8], file: &str) -> Result<u32> {
    let bytes = take(rest, 4, file)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn string(rest: &mut &[u8], file: &str) -> Result<String> {
    let len = number(rest, file)? as usize;
    Ok(String::from_utf8_lossy(take(rest, len, file)?).into_owned())
}

/// Something a recipe uses up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ingredient {
    /// The database record, normalized.
    pub record: String,
    pub name: String,
    pub count: u32,
}

/// What a blueprint makes and what the smith asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    /// Record of the item or component that comes out.
    pub result: String,
    pub ingredients: Vec<Ingredient>,
    /// The iron bits the smith takes.
    pub cost: u32,
}

const INGREDIENT_FIELDS: [&str; 7] = [
    "reagentBase",
    "reagent1",
    "reagent2",
    "reagent3",
    "reagent4",
    "reagent5",
    "reagent6",
];

/// The record of the smith's panel; it lists the recipes every smith knows.
const SMITH_PANEL: &str = "records/ui/inventor/craftingpanel/crafting_table.dbr";

impl GameData {
    /// The blueprints every smith knows from the start; no savegame lists them.
    pub fn start_recipes(&self) -> Result<Vec<String>> {
        Ok(match self.db.record(SMITH_PANEL)? {
            Some(panel) => panel
                .texts("craftingDefaultRecipes")
                .into_iter()
                .filter(|blueprint| !blueprint.is_empty())
                .map(str::to_string)
                .collect(),
            None => Vec::new(),
        })
    }

    /// The recipe of a blueprint record; `None` when the database does not
    /// know it or it makes nothing.
    pub fn recipe(&self, blueprint: &str) -> Result<Option<Recipe>> {
        let Some(record) = self.db.record(blueprint)? else {
            return Ok(None);
        };
        // A recipe for a magic item names a loot table and, apart from it, the base item.
        let Some(result) = record
            .text("forcedRandomArtifactName")
            .or_else(|| record.text("artifactName"))
        else {
            return Ok(None);
        };
        let mut ingredients: Vec<Ingredient> = Vec::new();
        for field in INGREDIENT_FIELDS {
            let Some(name) = record.text(&format!("{field}BaseName")) else {
                continue;
            };
            let count = record.number(&format!("{field}Quantity")) as u32;
            let name = normalize(name);
            match ingredients.iter_mut().find(|i| i.record == name) {
                Some(known) => known.count += count,
                None => ingredients.push(Ingredient {
                    name: self.item_name(&name)?,
                    record: name,
                    count,
                }),
            }
        }
        let cost = record
            .text("artifactCreationCost")
            .and_then(|cost| cost.parse::<f32>().ok())
            .unwrap_or_else(|| record.number("artifactCreationCost"));
        Ok(Some(Recipe {
            result: normalize(result),
            ingredients,
            cost: cost as u32,
        }))
    }

    /// The display name of an item record, or the record when it has none.
    fn item_name(&self, record: &str) -> Result<String> {
        let tag = self
            .db
            .record(record)?
            .and_then(|r| r.text("description").map(str::to_string));
        Ok(match tag {
            Some(tag) => self.text(&tag),
            None => record.to_string(),
        })
    }
}
