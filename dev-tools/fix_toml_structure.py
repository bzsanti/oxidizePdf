#!/usr/bin/env python3
"""
Script to fix the structure of ISO_VERIFICATION_STATUS.toml
Converts ["status.10.1"] to [status."10.1"] for proper parsing
"""

import re
import sys
from pathlib import Path

def fix_toml_structure(content):
    """
    Converts the incorrect key structure to the correct one:
    From: ["status.10.1"]
    To:   [status."10.1"]
    """
    # Pattern to find all the status keys
    pattern = r'\["status\.([^"]+)"\]'
    
    def replacement(match):
        requirement_id = match.group(1)
        return f'[status."{requirement_id}"]'
    
    fixed_content = re.sub(pattern, replacement, content)
    
    return fixed_content

def main():
    project_root = Path(__file__).parent.parent
    status_file = project_root / "ISO_VERIFICATION_STATUS.toml"
    
    if not status_file.exists():
        print(f"❌ Error: {status_file} not found")
        sys.exit(1)
    
    print(f"📄 Fixing TOML structure: {status_file}")
    
    # Create backup
    backup_file = status_file.with_suffix(status_file.suffix + '.structure_backup')
    content = status_file.read_text()
    backup_file.write_text(content)
    print(f"💾 Backup created: {backup_file}")
    
    # Show a sample of the original structure
    original_keys = re.findall(r'\["status\.[^]]+\]', content)[:3]
    if original_keys:
        print("\n🔍 Original structure (sample):")
        for key in original_keys:
            print(f"  {key}")
    
    # Apply the fix
    print("\n🔧 Fixing structure...")
    fixed_content = fix_toml_structure(content)
    
    # Verify changes
    if content != fixed_content:
        # Write the fixed file
        status_file.write_text(fixed_content)
        
        # Show a fixed sample
        fixed_keys = re.findall(r'\[status\.[^]]+\]', fixed_content)[:3]
        print("\n✅ New structure (sample):")
        for key in fixed_keys:
            print(f"  {key}")
        
        print(f"\n✅ Structure fixed: {status_file}")
        
        # Validate with Python TOML
        try:
            import toml
            data = toml.loads(fixed_content)
            status_count = len(data.get('status', {}))
            print(f"\n🎯 Validation: {status_count} status entries parsed correctly")
        except Exception as e:
            print(f"\n❌ TOML validation error: {e}")
            # Restore backup
            status_file.write_text(content)
            print("🔄 Backup restored")
    else:
        print("\n🤔 No structure changes needed were found")

if __name__ == "__main__":
    main()