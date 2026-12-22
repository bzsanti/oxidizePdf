#!/usr/bin/env python3
"""
Converts ISO_REQUIREMENTS_MASTER.json to ISO_COMPLIANCE_MATRIX.toml
IMMUTABLE matrix - definitions only, no verification state.
"""

import json
import toml
from pathlib import Path
from datetime import datetime
import sys

def load_json_requirements(json_path):
    """Load the master JSON file"""
    print(f"Loading {json_path}...")
    with open(json_path, 'r', encoding='utf-8') as f:
        data = json.load(f)
    
    print(f"Total requirements: {data['metadata']['total_requirements']}")
    return data

def convert_section_to_toml(section_name, section_data, toml_data):
    """Convert one JSON section to TOML format"""
    section_key = section_name.replace('section_', 'section_')
    
    # Extract the section information
    section_info = {
        'name': section_name.split('_')[2].title() if len(section_name.split('_')) > 2 else 'Unknown',
        'iso_section': section_name.split('_')[1] if len(section_name.split('_')) > 1 else 'Unknown',
        'total_requirements': len(section_data)
    }
    
    # Map more descriptive section names
    section_names = {
        'syntax': 'Document Syntax',
        'graphics': 'Graphics', 
        'text': 'Text',
        'rendering': 'Rendering',
        'transparency': 'Transparency',
        'interactive': 'Interactive Features',
        'multimedia': 'Multimedia Features',
        'interchange': 'Document Interchange'
    }
    
    section_suffix = section_name.split('_')[-1] if '_' in section_name else section_name
    section_info['name'] = section_names.get(section_suffix, section_suffix.title())
    
    toml_data[section_key] = section_info
    
    # Convert requirements
    requirements = []
    for req in section_data:
        requirement = {
            'id': req['id'],
            'name': f"Requirement {req['id']}",  # Basic name
            'description': req['text'][:200] + '...' if len(req['text']) > 200 else req['text'],
            'iso_reference': f"Page {req['page']}, Section {req['id']}",
            'requirement_type': req['requirement_type'],
            'page': req['page'],
            'original_text': req['text']  # Full original text
        }
        
        # Clean problematic characters for TOML
        requirement['description'] = requirement['description'].replace('\n', ' ').replace('\r', '')
        requirement['original_text'] = requirement['original_text'].replace('\n', ' ').replace('\r', '')
        
        requirements.append(requirement)
    
    toml_data[section_key]['requirements'] = requirements
    print(f"  Section {section_key}: {len(requirements)} requirements")

def create_compliance_matrix_toml(json_data):
    """Create the compliance matrix TOML structure"""
    toml_data = {
        'metadata': {
            'version': datetime.now().strftime('%Y-%m-%d'),
            'total_features': json_data['metadata']['total_requirements'],
            'specification': 'ISO 32000-1:2008',
            'methodology': 'docs/ISO_TESTING_METHODOLOGY.md',
            'source_file': 'ISO_REQUIREMENTS_MASTER.json',
            'extraction_date': json_data['metadata']['extraction_date'],
            'immutable': True,  # Marks this file as immutable
            'note': 'This file must NOT be modified. Verification state lives in ISO_VERIFICATION_STATUS.toml'
        }
    }
    
    # Convert sections
    print("\nConverting sections:")
    for section_name, section_data in json_data['sections'].items():
        convert_section_to_toml(section_name, section_data, toml_data)
    
    # Add overall summary
    toml_data['overall_summary'] = {
        'total_sections': len(json_data['sections']),
        'total_requirements': json_data['metadata']['total_requirements'],
        'by_type': json_data['summary']['by_type'],
        'by_section': json_data['summary']['by_section']
    }
    
    # Validation tools
    toml_data['validation_tools'] = {
        'external_validators': ['qpdf', 'verapdf', 'pdftk'],
        'internal_parser': True,
        'reference_pdfs': False,
        'automated_testing': True
    }
    
    return toml_data

def save_toml_file(toml_data, output_path):
    """Save the TOML file"""
    print(f"\nSaving {output_path}...")
    
    # Create directory if it does not exist
    output_path.parent.mkdir(parents=True, exist_ok=True)
    
    with open(output_path, 'w', encoding='utf-8') as f:
        # Write metadata at the top
        f.write("# ISO 32000-1:2008 Compliance Matrix\n")
        f.write("# IMMUTABLE FILE - DO NOT MODIFY\n")
        f.write("# Verification state lives in ISO_VERIFICATION_STATUS.toml\n")
        f.write(f"# Generated: {datetime.now().isoformat()}\n\n")
        
        toml.dump(toml_data, f)
    
    print(f"✓ File saved: {output_path}")

def main():
    # File paths
    script_dir = Path(__file__).parent
    project_root = script_dir.parent
    json_path = project_root / "ISO_REQUIREMENTS_MASTER.json"
    toml_path = project_root / "ISO_COMPLIANCE_MATRIX.toml"
    
    print("=== JSON to TOML Conversion for the ISO Matrix ===")
    print(f"Input: {json_path}")
    print(f"Output: {toml_path}")
    
    if not json_path.exists():
        print(f"ERROR: {json_path} not found")
        sys.exit(1)
    
    # Load JSON
    json_data = load_json_requirements(json_path)
    
    # Convert to TOML
    print("\nConverting JSON structure to TOML...")
    toml_data = create_compliance_matrix_toml(json_data)
    
    # Save TOML
    save_toml_file(toml_data, toml_path)
    
    print(f"\n✓ Conversion completed")
    print(f"✓ Immutable matrix created: {toml_path}")
    print(f"✓ Total requirements: {toml_data['metadata']['total_features']}")
    print(f"✓ Total sections: {toml_data['overall_summary']['total_sections']}")
    
    print("\nNext step: Create ISO_VERIFICATION_STATUS.toml with all requirements at level 0")

if __name__ == '__main__':
    main()